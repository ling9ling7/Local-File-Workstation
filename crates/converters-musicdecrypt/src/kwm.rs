//! 酷我音乐 KWM 解密（老版：1024 字节头 + 32 字节循环异或密钥）。
//! 密钥恢复移植自 MIT 实现 music_unlock/formats/kwm.py：相邻相同块（全零明文）
//! + 尾块半交换回退，多候选时以音频容器嗅探交叉验证。

use crate::{sniff_inner, unknown_probe, MusicPlatform, MusicProbe, ProgressWriter};
use fw_error::{AppError, AppResult};
use std::io::{Read, Write};
use std::path::Path;

const HEADER_LEN: usize = 1024;
const KEY_LEN: usize = 32;
const MAX_SCAN_CHUNKS: usize = 2048;

fn try_key(data_head: &[u8], key: &[u8; KEY_LEN]) -> Option<&'static str> {
    // data_head 是 body 前 4096 字节（已去掉 1024 头），按 key 循环异或后剥前导零嗅探
    let mut probe = Vec::with_capacity(data_head.len());
    for (i, &b) in data_head.iter().enumerate() {
        probe.push(b ^ key[i & (KEY_LEN - 1)]);
    }
    let stripped: &[u8] = {
        let mut s = probe.as_slice();
        while !s.is_empty() && s[0] == 0 {
            s = &s[1..];
        }
        &s[..s.len().min(64)]
    };
    sniff_inner(stripped)
}

fn recover_key(body_head: &[u8]) -> Option<[u8; KEY_LEN]> {
    let mut candidates: Vec<[u8; KEY_LEN]> = Vec::new();
    let chunk = |i: usize| -> Option<[u8; KEY_LEN]> {
        let s = i * KEY_LEN;
        if s + KEY_LEN > body_head.len() {
            None
        } else {
            let mut k = [0u8; KEY_LEN];
            k.copy_from_slice(&body_head[s..s + KEY_LEN]);
            Some(k)
        }
    };
    let mut prev = chunk(0)?;
    let n_chunks = (body_head.len() / KEY_LEN).min(MAX_SCAN_CHUNKS);
    for i in 1..n_chunks {
        let cur = chunk(i)?;
        if cur == prev {
            candidates.push(cur);
        }
        prev = cur;
    }
    if n_chunks > 0 {
        let tail = prev;
        let mut swapped = [0u8; KEY_LEN];
        swapped[..KEY_LEN / 2].copy_from_slice(&tail[KEY_LEN / 2..]);
        swapped[KEY_LEN / 2..].copy_from_slice(&tail[..KEY_LEN / 2]);
        candidates.push(swapped);
    }
    for key in &candidates {
        if try_key(body_head, key).is_some() {
            return Some(*key);
        }
    }
    for i in 0..(body_head.len() / KEY_LEN).min(64) {
        if let Some(key) = chunk(i)
            && try_key(body_head, &key).is_some()
        {
            return Some(key);
        }
    }
    candidates.first().copied()
}

pub fn probe(path: &Path, size: u64) -> AppResult<MusicProbe> {
    if size < (HEADER_LEN + KEY_LEN * 2) as u64 {
        return Ok(unknown_probe(MusicPlatform::KuWo, size, "文件过短"));
    }
    let mut f = std::fs::File::open(path)?;
    use std::io::Seek;
    f.seek(std::io::SeekFrom::Start(HEADER_LEN as u64))?;
    let mut head = vec![0u8; 4096.min((size as usize).saturating_sub(HEADER_LEN))];
    f.read_exact(&mut head)?;
    let key = match recover_key(&head) {
        Some(k) => k,
        None => return Ok(unknown_probe(MusicPlatform::KuWo, size, "密钥恢复失败")),
    };
    let (fmt, extn, confirmed) = match try_key(&head, &key) {
        Some(f) => (f.to_string(), f.to_string(), true),
        None => ("unknown".into(), "bin".into(), false),
    };
    Ok(MusicProbe {
        platform: MusicPlatform::KuWo,
        inner_format: fmt,
        extension: extn,
        format_confirmed: confirmed,
        title: String::new(),
        artists: Vec::new(),
        album: String::new(),
        bitrate: None,
        duration_ms: None,
        size_bytes: size,
        has_cover: false,
        note: String::new(),
    })
}

pub fn execute(
    input: &Path,
    writer: &mut ProgressWriter<impl FnMut(f64)>,
    cancelled: &dyn Fn() -> bool,
) -> AppResult<()> {
    let size = std::fs::metadata(input)?.len();
    if size < (HEADER_LEN + KEY_LEN * 2) as u64 {
        return Err(AppError::UnsupportedFormat("文件过短，不是有效的 KWM 文件".into()));
    }
    let mut f = std::fs::File::open(input)?;
    use std::io::Seek;
    f.seek(std::io::SeekFrom::Start(HEADER_LEN as u64))?;
    let mut head = vec![0u8; 4096.min((size as usize).saturating_sub(HEADER_LEN))];
    f.read_exact(&mut head)?;
    let key = recover_key(&head).ok_or_else(|| {
        AppError::UnsupportedFormat("KWM 密钥恢复失败（未找到可解出音频头的候选密钥）".into())
    })?;
    if try_key(&head, &key).is_none() {
        return Err(AppError::UnsupportedFormat(
            "KWM 解密后无法识别音频容器（密钥可能不正确或文件已损坏）".into(),
        ));
    }
    f.seek(std::io::SeekFrom::Start(HEADER_LEN as u64))?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut offset: u64 = 0;
    loop {
        if cancelled() {
            return Err(AppError::Cancelled);
        }
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        for (j, b) in buf[..n].iter_mut().enumerate() {
            *b ^= key[(offset as usize + j) & (KEY_LEN - 1)];
        }
        writer.write_all(&buf[..n])?;
        offset += n as u64;
    }
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_kwm(plain: &[u8], key: &[u8; KEY_LEN]) -> Vec<u8> {
        let mut out = vec![0u8; HEADER_LEN];
        for (i, &b) in plain.iter().enumerate() {
            out.push(b ^ key[i & (KEY_LEN - 1)]);
        }
        out
    }

    #[test]
    fn kwm_recovers_key_and_sniffs_flac() {
        let key = [0xABu8; KEY_LEN];
        let mut plain = Vec::from(&b"fLaC\x80\x00\x00"[..]);
        // 插入全零区制造相邻相同块：明文 1000..1031 全零 -> 密文两块相同
        plain.extend(vec![0x55u8; 1000]);
        plain.extend(vec![0u8; 64]);
        plain.extend((0..8000u32).map(|i| ((i * 17) & 0xFF) as u8));
        let enc = make_kwm(&plain, &key);
        let dir = std::env::temp_dir().join("fw_kwm_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("t.kwm");
        std::fs::write(&p, &enc).unwrap();
        let probe = probe(&p, enc.len() as u64).unwrap();
        assert_eq!(probe.inner_format, "flac");
        assert!(probe.format_confirmed);
        let _ = std::fs::remove_file(&p);
    }
}
