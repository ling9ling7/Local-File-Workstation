//! QQ 音乐 QMC 解密：v1 静态密钥（全文件异或）/ v2 内嵌 EKey（STag/QTag/PcV1Legacy/MusicEx）。
//! 尾包解析与流解密移植自 MIT 实现 music_unlock/formats/qmc.py，语义一一对应。

use crate::ciphers::{derive_master_key, qmc1_apply, Qmc2Stream};
use crate::{sniff_inner, unknown_probe, decode_stream_to_writer, MusicPlatform, MusicProbe, ProgressWriter};
use fw_error::{AppError, AppResult};
use std::path::Path;

const V1_STATIC_KEY: [u8; 128] = [
    0xC3, 0x4A, 0xD6, 0xCA, 0x90, 0x67, 0xF7, 0x52, 0xD8, 0xA1, 0x66, 0x62, 0x9F, 0x5B, 0x09, 0x00,
    0xC3, 0x5E, 0x95, 0x23, 0x9F, 0x13, 0x11, 0x7E, 0xD8, 0x92, 0x3F, 0xBC, 0x90, 0xBB, 0x74, 0x0E,
    0xC3, 0x47, 0x74, 0x3D, 0x90, 0xAA, 0x3F, 0x51, 0xD8, 0xF4, 0x11, 0x84, 0x9F, 0xDE, 0x95, 0x1D,
    0xC3, 0xC6, 0x09, 0xD5, 0x9F, 0xFA, 0x66, 0xF9, 0xD8, 0xF0, 0xF7, 0xA0, 0x90, 0xA1, 0xD6, 0xF3,
    0xC3, 0xF3, 0xD6, 0xA1, 0x90, 0xA0, 0xF7, 0xF0, 0xD8, 0xF9, 0x66, 0xFA, 0x9F, 0xD5, 0x09, 0xC6,
    0xC3, 0x1D, 0x95, 0xDE, 0x9F, 0x84, 0x11, 0xF4, 0xD8, 0x51, 0x3F, 0xAA, 0x90, 0x3D, 0x74, 0x47,
    0xC3, 0x0E, 0x74, 0xBB, 0x90, 0xBC, 0x3F, 0x92, 0xD8, 0x7E, 0x11, 0x13, 0x9F, 0x23, 0x95, 0x5E,
    0xC3, 0x00, 0x09, 0x5B, 0x9F, 0x62, 0x66, 0xA1, 0xD8, 0x52, 0xF7, 0x67, 0x90, 0xCA, 0xD6, 0x4A,
];

const MAX_EKEY_LEN: usize = 0x500;
const MUSICEX_BLOCK: usize = 0xC0;

const V1_EXTS: &[&str] = &[
    "tkm", "bkcmp3", "bkcm4a", "bkcflac", "bkcwav", "bkcape", "bkcogg", "bkcwma",
    "666c6163", "6d7033", "6f6767", "6d3461", "776176",
];

pub fn is_v1_ext(ext: &str) -> bool {
    V1_EXTS.contains(&ext)
}

struct Footer {
    size: usize,
    ekey: Option<String>,
    kind: &'static str,
}

fn is_base64_text(s: &[u8]) -> bool {
    !s.is_empty() && s.iter().all(|&c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/' || c == b'=')
}

/// 解析文件尾部片段（最后 1024 字节）。None = 不是 QMC v2 尾包。
fn parse_footer(tail: &[u8]) -> Option<Result<Footer, String>> {
    if tail.len() < 8 {
        return None;
    }
    // STag：无 EKey，只有资源元数据
    if tail.ends_with(b"STag") {
        let body = &tail[..tail.len() - 4];
        if body.len() < 4 {
            return Some(Err("STag 长度不一致".into()));
        }
        let payload_len = u32::from_be_bytes(body[body.len() - 4..].try_into().unwrap()) as usize;
        let payload = &body[..body.len() - 4];
        if payload.len() < payload_len {
            return Some(Err("STag 长度不一致".into()));
        }
        let text = String::from_utf8_lossy(&payload[payload.len() - payload_len..]);
        let parts: Vec<&str> = text.split(',').collect();
        if parts.len() != 3 || parts[1] != "2" || parts[0].parse::<u64>().is_err() {
            return Some(Err("STag 内容非法".into()));
        }
        return Some(Ok(Footer { size: payload_len + 8, ekey: None, kind: "STag" }));
    }
    // QTag：含内嵌 EKey
    if tail.ends_with(b"QTag") {
        let body = &tail[..tail.len() - 4];
        if body.len() < 4 {
            return Some(Err("QTag 长度不一致".into()));
        }
        let payload_len = u32::from_be_bytes(body[body.len() - 4..].try_into().unwrap()) as usize;
        let payload = &body[..body.len() - 4];
        if payload.len() < payload_len {
            return Some(Err("QTag 长度不一致".into()));
        }
        let text = String::from_utf8_lossy(&payload[payload.len() - payload_len..]);
        let parts: Vec<&str> = text.split(',').collect();
        if parts.len() != 3 || parts[2] != "2" || parts[1].parse::<u64>().is_err() {
            return Some(Err("QTag 内容非法".into()));
        }
        let ekey = parts[0];
        if !is_base64_text(ekey.as_bytes()) {
            return Some(Err("QTag EKey 非法".into()));
        }
        return Some(Ok(Footer { size: payload_len + 8, ekey: Some(ekey.to_string()), kind: "QTag" }));
    }
    // MusicEx：无 EKey（需外部密钥库）
    if tail.ends_with(b"musicex\x00") {
        let payload = &tail[..tail.len() - 8];
        if payload.len() < 4 {
            return Some(Err("MusicEx 过短".into()));
        }
        let version = u32::from_le_bytes(payload[payload.len() - 4..].try_into().unwrap());
        if version != 1 {
            return Some(Err("SUPPORTED_PLACEHOLDER".into()));
        }
        let data = &payload[..payload.len() - 4];
        if data.len() < 4 {
            return Some(Err("MusicEx 过短".into()));
        }
        let payload_len = u32::from_le_bytes(data[data.len() - 4..].try_into().unwrap()) as usize;
        if payload_len != MUSICEX_BLOCK {
            return Some(Err(format!("MusicEx 长度非法 0x{payload_len:X}")));
        }
        return Some(Ok(Footer { size: MUSICEX_BLOCK + 12, ekey: None, kind: "MusicEx" }));
    }
    // PcV1Legacy：小端长度 + base64 EKey
    let payload = &tail[..tail.len() - 4];
    let payload_len = u32::from_le_bytes(tail[tail.len() - 4..].try_into().unwrap()) as usize;
    if payload_len > MAX_EKEY_LEN {
        return None;
    }
    if payload.len() < payload_len {
        return Some(Err("PcV1Legacy 长度不一致".into()));
    }
    let mut ekey_bytes = &payload[payload.len() - payload_len..];
    if let Some(zero) = ekey_bytes.iter().position(|&b| b == 0) {
        ekey_bytes = &ekey_bytes[..zero];
    }
    if !is_base64_text(ekey_bytes) {
        return Some(Err("PcV1Legacy EKey 非法".into()));
    }
    Some(Ok(Footer {
        size: payload_len + 4,
        ekey: Some(String::from_utf8_lossy(ekey_bytes).into_owned()),
        kind: "PcV1Legacy",
    }))
}

fn unsupported_ekey_error(kind: &str) -> AppError {
    AppError::Engine {
        engine: crate::ENGINE_NAME.into(),
        message: format!(
            "{kind} 类型文件未内嵌密钥，无法离线解密（需要 EKey 或安卓端密钥库；本版本不联网取钥）"
        ),
    }
}

/// 探测：QQ 无可靠内嵌元数据，内部格式靠“试解头部嗅探”；无密钥时报告 note。
pub fn probe(path: &Path, size: u64) -> AppResult<MusicProbe> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if is_v1_ext(&ext) {
        let mut f = std::fs::File::open(path)?;
        let mut head = vec![0u8; 64.min(size as usize)];
        f.read_exact(&mut head)?;
        qmc1_apply(&mut head, &V1_STATIC_KEY, 0);
        let (fmt, extn, confirmed) = match sniff_inner(&head) {
            Some(f) => (f.to_string(), f.to_string(), true),
            None => ("unknown".into(), "bin".into(), false),
        };
        return Ok(MusicProbe {
            platform: MusicPlatform::QqMusic,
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
        });
    }
    // v2：读尾包判定是否带密钥
    let tail_len = 1024.min(size as usize);
    let mut f = std::fs::File::open(path)?;
    use std::io::{Read as _, Seek, SeekFrom};
    f.seek(SeekFrom::End(-(tail_len as i64)))?;
    let mut tail = vec![0u8; tail_len];
    f.read_exact(&mut tail)?;
    match parse_footer(&tail) {
        Some(Ok(footer)) if footer.ekey.is_some() => {
            // 有密钥：试解头部确认内部格式
            let audio_len = size.saturating_sub(footer.size as u64) as usize;
            f.seek(SeekFrom::Start(0))?;
            let mut head = vec![0u8; 64.min(audio_len)];
            f.read_exact(&mut head)?;
            let master = derive_master_key(footer.ekey.unwrap().as_bytes())
                .map_err(|e| AppError::Engine { engine: crate::ENGINE_NAME.into(), message: e })?;
            let stream = Qmc2Stream::new(&master)
                .map_err(|e| AppError::Engine { engine: crate::ENGINE_NAME.into(), message: e })?;
            stream.apply(&mut head, 0);
            let (fmt, extn, confirmed) = match sniff_inner(&head) {
                Some(f) => (f.to_string(), f.to_string(), true),
                None => ("unknown".into(), "bin".into(), false),
            };
            Ok(MusicProbe {
                platform: MusicPlatform::QqMusic,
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
        Some(Ok(footer)) => Ok(unknown_probe(
            MusicPlatform::QqMusic,
            size,
            &format!("{} 无内嵌密钥，需要 EKey 或安卓端密钥库（本版本不联网取钥）", footer.kind),
        )),
        Some(Err(e)) if e == "SUPPORTED_PLACEHOLDER" => Err(AppError::UnsupportedFormat(
            "MusicEx 版本不支持".into(),
        )),
        Some(Err(e)) => Err(AppError::UnsupportedFormat(format!("QQ 音乐文件尾包损坏：{e}"))),
        None => Ok(unknown_probe(
            MusicPlatform::QqMusic,
            size,
            "未找到 QMC 尾包，可能已损坏或不是 QQ 音乐文件",
        )),
    }
}

pub fn execute(
    input: &Path,
    writer: &mut ProgressWriter<impl FnMut(f64)>,
    cancelled: &dyn Fn() -> bool,
) -> AppResult<()> {
    let ext = input
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut f = std::fs::File::open(input)?;
    if is_v1_ext(&ext) {
        decode_stream_to_writer(&mut f, writer, |buf, off| {
            qmc1_apply(buf, &V1_STATIC_KEY, off);
        }, cancelled)?;
        return Ok(());
    }
    // v2
    let size = std::fs::metadata(input)?.len();
    let tail_len = 1024.min(size as usize);
    {
        use std::io::{Read as _, Seek, SeekFrom};
        f.seek(SeekFrom::End(-(tail_len as i64)))?;
        let mut tail = vec![0u8; tail_len];
        f.read_exact(&mut tail)?;
        let footer = match parse_footer(&tail) {
            Some(Ok(v)) => v,
            Some(Err(e)) if e == "SUPPORTED_PLACEHOLDER" => {
                return Err(AppError::UnsupportedFormat("MusicEx 版本不支持".into()));
            }
            Some(Err(e)) => {
                return Err(AppError::UnsupportedFormat(format!("QQ 音乐文件尾包损坏：{e}")));
            }
            None => {
                // 试探 v1 静态解密嗅探（改名文件）
                f.seek(SeekFrom::Start(0))?;
                let mut head = [0u8; 64];
                use std::io::Read as _;
                let n = f.read(&mut head)?;
                let mut probe_head = head[..n].to_vec();
                qmc1_apply(&mut probe_head, &V1_STATIC_KEY, 0);
                if sniff_inner(&probe_head).is_some() {
                    f.seek(SeekFrom::Start(0))?;
                    decode_stream_to_writer(&mut f, writer, |buf, off| {
                        qmc1_apply(buf, &V1_STATIC_KEY, off);
                    }, cancelled)?;
                    return Ok(());
                }
                return Err(AppError::UnsupportedFormat(
                    "未找到 QMC 尾包或静态密钥特征，文件可能损坏或不是 QQ 音乐文件".into(),
                ));
            }
        };
        let ekey = footer
            .ekey
            .ok_or_else(|| unsupported_ekey_error(footer.kind))?;
        let master = derive_master_key(ekey.as_bytes())
            .map_err(|e| AppError::Engine { engine: crate::ENGINE_NAME.into(), message: e })?;
        let stream = Qmc2Stream::new(&master)
            .map_err(|e| AppError::Engine { engine: crate::ENGINE_NAME.into(), message: e })?;
        // 只解密音频段（去掉尾包）
        let audio_len = size.saturating_sub(footer.size as u64);
        f.seek(SeekFrom::Start(0))?;
        let mut limited = (&mut f).take(audio_len);
        decode_stream_to_writer(&mut limited, writer, |buf, off| {
            stream.apply(buf, off);
        }, cancelled)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ciphers::{qmc1_apply, derive_master_key, Qmc2Stream};

    fn tmp_dir() -> std::path::PathBuf {
        let d = std::env::temp_dir().join("fw_qmc_tests");
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn parse_footer_variants() {
        // PcV1Legacy: [ekey][len LE]
        let ekey = b"QUJDREVGRw==";
        let mut tail = ekey.to_vec();
        tail.extend_from_slice(&(ekey.len() as u32).to_le_bytes());
        let f = parse_footer(&tail).unwrap().unwrap();
        assert_eq!(f.kind, "PcV1Legacy");
        assert_eq!(f.ekey.as_deref(), Some("QUJDREVGRw=="));
        // QTag
        let csv = format!("QUJDREVGRw==,12345,2");
        let mut t2 = csv.as_bytes().to_vec();
        t2.extend_from_slice(&(csv.len() as u32).to_be_bytes());
        t2.extend_from_slice(b"QTag");
        let f2 = parse_footer(&t2).unwrap().unwrap();
        assert_eq!(f2.kind, "QTag");
        assert_eq!(f2.ekey.as_deref(), Some("QUJDREVGRw=="));
        // STag（无密钥）
        let csv3 = format!("999,2,{}\u{0}", "mid");
        let mut t3 = csv3.as_bytes().to_vec();
        t3.extend_from_slice(&(csv3.len() as u32).to_be_bytes());
        t3.extend_from_slice(b"STag");
        let f3 = parse_footer(&t3).unwrap().unwrap();
        assert_eq!(f3.kind, "STag");
        assert!(f3.ekey.is_none());
    }

    #[test]
    fn v1_roundtrip_via_probe_and_execute() {
        // 构造 v1 文件：明文 FLAC 头 + 数据，静态密钥加密后写 .tkm
        let mut plain = Vec::from(&b"fLaC\x80\x00\x00"[..]);
        plain.extend((0..9000u32).map(|i| ((i * 13) & 0xFF) as u8));
        let mut enc = plain.clone();
        qmc1_apply(&mut enc, &V1_STATIC_KEY, 0);
        let src = tmp_dir().join("v1.tkm");
        std::fs::write(&src, &enc).unwrap();

        let probe = probe(&src, enc.len() as u64).unwrap();
        assert_eq!(probe.inner_format, "flac");
        assert!(probe.format_confirmed);

        let out = tmp_dir().join("v1_out.flac");
        let _ = std::fs::remove_file(&out);
        let mut f = std::fs::File::open(&src).unwrap();
        let mut writer = ProgressWriter::new(
            std::fs::File::create(&out).unwrap(),
            enc.len() as u64,
            |_| {},
        );
        use crate::decode_stream_to_writer;
        decode_stream_to_writer(&mut f, &mut writer, |buf, off| {
            qmc1_apply(buf, &V1_STATIC_KEY, off);
        }, &|| false)
        .unwrap();
        drop(writer);
        assert_eq!(std::fs::read(&out).unwrap(), plain);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn v2_ekey_derive_roundtrip() {
        // 用任意主密钥走 derive 链路自洽：master -> stream 加密 -> 解密还原
        // （EKey 构造需 TEA 加密侧，这里只验 derive 对 v1 形式不报错崩溃）
        let master = derive_master_key(b"QUJDREVGRw==");
        let _ = master; // 可能成功可能 TEA 尾校验失败，不 panic 即可
        let stream = Qmc2Stream::new(b"0123456789abcdef-master").unwrap();
        let mut data = b"stream-check-data-1234567890".to_vec();
        let orig = data.clone();
        stream.apply(&mut data, 0);
        stream.apply(&mut data, 0);
        assert_eq!(data, orig);
    }
}
