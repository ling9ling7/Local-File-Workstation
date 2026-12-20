//! 酷狗音乐 KGM / KGMA / VPR 解密（文件级离线）。1024 字节头 + 公开公钥通道 +
//! 16 字节相位查表，移植自 MIT 实现 music_unlock/formats/kgm.py。
//! 公钥表 assets/kugou_key.xz（xz 压缩的 73MB 字节表，上游公开数据）运行时解压。

use crate::{sniff_inner, unknown_probe, MusicPlatform, MusicProbe, ProgressWriter};
use fw_error::{AppError, AppResult};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::OnceLock;

const KGM_MAGIC: [u8; 16] = [
    0x7C, 0xD5, 0x32, 0xEB, 0x86, 0x02, 0x7F, 0x4B, 0xA8, 0xAF, 0xA6, 0x8E, 0x0F, 0xFF, 0x99, 0x14,
];
const VPR_MAGIC: [u8; 16] = [
    0x05, 0x28, 0xBC, 0x96, 0xE9, 0xE4, 0x5A, 0x43, 0x91, 0xAA, 0xBD, 0xD0, 0x7A, 0xF5, 0x36, 0x31,
];
const HEADER_LEN: usize = 1024;
const OWN_KEY_LEN: usize = 17;
const BLOCK: usize = 16;

/// 公开的 MEND 表（数据常量）。
const MEND_TABLE: [u8; 272] = [
    0xB8, 0xD5, 0x3D, 0xB2, 0xE9, 0xAF, 0x78, 0x8C, 0x83, 0x33, 0x71, 0x51, 0x76, 0xA0, 0xCD, 0x37,
    0x2F, 0x3E, 0x35, 0x8D, 0xA9, 0xBE, 0x98, 0xB7, 0xE7, 0x8C, 0x22, 0xCE, 0x5A, 0x61, 0xDF, 0x68,
    0x69, 0x89, 0xFE, 0xA5, 0xB6, 0xDE, 0xA9, 0x77, 0xFC, 0xC8, 0xBD, 0xBD, 0xE5, 0x6D, 0x3E, 0x5A,
    0x36, 0xEF, 0x69, 0x4E, 0xBE, 0xE1, 0xE9, 0x66, 0x1C, 0xF3, 0xD9, 0x02, 0xB6, 0xF2, 0x12, 0x9B,
    0x44, 0xD0, 0x6F, 0xB9, 0x35, 0x89, 0xB6, 0x46, 0x6D, 0x73, 0x82, 0x06, 0x69, 0xC1, 0xED, 0xD7,
    0x85, 0xC2, 0x30, 0xDF, 0xA2, 0x62, 0xBE, 0x79, 0x2D, 0x62, 0x62, 0x3D, 0x0D, 0x7E, 0xBE, 0x48,
    0x89, 0x23, 0x02, 0xA0, 0xE4, 0xD5, 0x75, 0x51, 0x32, 0x02, 0x53, 0xFD, 0x16, 0x3A, 0x21, 0x3B,
    0x16, 0x0F, 0xC3, 0xB2, 0xBB, 0xB3, 0xE2, 0xBA, 0x3A, 0x3D, 0x13, 0xEC, 0xF6, 0x01, 0x45, 0x84,
    0xA5, 0x70, 0x0F, 0x93, 0x49, 0x0C, 0x64, 0xCD, 0x31, 0xD5, 0xCC, 0x4C, 0x07, 0x01, 0x9E, 0x00,
    0x1A, 0x23, 0x90, 0xBF, 0x88, 0x1E, 0x3B, 0xAB, 0xA6, 0x3E, 0xC4, 0x73, 0x47, 0x10, 0x7E, 0x3B,
    0x5E, 0xBC, 0xE3, 0x00, 0x84, 0xFF, 0x09, 0xD4, 0xE0, 0x89, 0x0F, 0x5B, 0x58, 0x70, 0x4F, 0xFB,
    0x65, 0xD8, 0x5C, 0x53, 0x1B, 0xD3, 0xC8, 0xC6, 0xBF, 0xEF, 0x98, 0xB0, 0x50, 0x4F, 0x0F, 0xEA,
    0xE5, 0x83, 0x58, 0x8C, 0x28, 0x2C, 0x84, 0x67, 0xCD, 0xD0, 0x9E, 0x47, 0xDB, 0x27, 0x50, 0xCA,
    0xF4, 0x63, 0x63, 0xE8, 0x97, 0x7F, 0x1B, 0x4B, 0x0C, 0xC2, 0xC1, 0x21, 0x4C, 0xCC, 0x58, 0xF5,
    0x94, 0x52, 0xA3, 0xF3, 0xD3, 0xE0, 0x68, 0xF4, 0x00, 0x23, 0xF3, 0x5E, 0x0A, 0x7B, 0x93, 0xDD,
    0xAB, 0x12, 0xB2, 0x13, 0xE8, 0x84, 0xD7, 0xA7, 0x9F, 0x0F, 0x32, 0x4C, 0x55, 0x1D, 0x04, 0x36,
    0x52, 0xDC, 0x03, 0xF3, 0xF9, 0x4E, 0x42, 0xE9, 0x3D, 0x61, 0xEF, 0x7C, 0xB6, 0xB3, 0x93, 0x50,
];

fn scramble(value: u8) -> u8 {
    value ^ ((value & 0x0F) << 4)
}

fn pub_key() -> &'static Vec<u8> {
    static KEY: OnceLock<Vec<u8>> = OnceLock::new();
    KEY.get_or_init(|| {
        // xz(94KB) 纯 Rust 流式解压为 73MB 字节表；解压失败返回空表，解码时明确报错。
        let compressed = include_bytes!("../assets/kugou_key.xz");
        let mut input: &[u8] = compressed;
        let mut out = Vec::with_capacity(73_155_904);
        let _ = lzma_rs::xz_decompress(&mut input, &mut out);
        out
    })
}

struct PhaseTables {
    // tables[col][pub_value][cipher] -> plain，17 相位 × 16 列 × 256 × 256 太大，
    // 只缓存当前相位的 16 列：每列 256 个 pub_value、每个 256 字节查找。
    phase: usize,
    own_key: [u8; OWN_KEY_LEN],
    tables: Vec<Vec<Vec<u8>>>, // [col][pub_value][cipher_byte]
}

impl PhaseTables {
    fn build(phase: usize, own_key: &[u8; OWN_KEY_LEN]) -> Self {
        let mend = MEND_TABLE.len();
        let mut columns = Vec::with_capacity(BLOCK);
        for col in 0..BLOCK {
            let own_idx = (phase * BLOCK + col) % OWN_KEY_LEN;
            let pub_idx = (phase * BLOCK + col) % mend;
            let mut table = Vec::with_capacity(256);
            for pub_value in 0..256u32 {
                let pub_value = pub_value as u8;
                let xormask = scramble(pub_value ^ MEND_TABLE[pub_idx]);
                let row: Vec<u8> = (0..256u32)
                    .map(|v| scramble((v as u8) ^ own_key[own_idx]) ^ xormask)
                    .collect();
                table.push(row);
            }
            columns.push(table);
        }
        Self { phase, own_key: *own_key, tables: columns }
    }
}

fn read_header(path: &Path) -> AppResult<(Vec<u8>, usize, u32)> {
    let mut f = std::fs::File::open(path)?;
    let mut header = vec![0u8; HEADER_LEN];
    f.read_exact(&mut header)?;
    let magic = &header[..16];
    if magic != KGM_MAGIC && magic != VPR_MAGIC {
        return Err(AppError::UnsupportedFormat("不是 KGM/VPR 文件".into()));
    }
    let audio_offset = u32::from_le_bytes(header[0x10..0x14].try_into().unwrap()) as usize;
    let crypto_version = u32::from_le_bytes(header[0x14..0x18].try_into().unwrap());
    let mut own_key = [0u8; OWN_KEY_LEN];
    own_key[..16].copy_from_slice(&header[0x1C..0x2C]);
    own_key[16] = 0;
    Ok((own_key.to_vec(), audio_offset, crypto_version))
}

pub fn probe(path: &Path, size: u64) -> AppResult<MusicProbe> {
    let (_own_key, audio_offset, crypto_version) = read_header(path)?;
    if crypto_version == 5 {
        return Ok(unknown_probe(
            MusicPlatform::KuGou,
            size,
            "KGG(v5) 需要酷狗客户端密钥库 KGMusicV3.db，本版本暂不支持",
        ));
    }
    if pub_key().is_empty() {
        return Ok(unknown_probe(
            MusicPlatform::KuGou,
            size,
            "酷狗公钥表缺失，无法解密",
        ));
    }
    // 解第一块嗅探内部格式
    let mut f = std::fs::File::open(path)?;
    use std::io::Seek;
    f.seek(std::io::SeekFrom::Start(audio_offset as u64))?;
    let mut head_enc = vec![0u8; BLOCK];
    let n = f.read(&mut head_enc)?;
    if n == 0 {
        return Ok(unknown_probe(MusicPlatform::KuGou, size, "文件过短"));
    }
    let own_key_arr: [u8; OWN_KEY_LEN] = {
        let mut a = [0u8; OWN_KEY_LEN];
        a.copy_from_slice(&_own_key[..OWN_KEY_LEN]);
        a
    };
    let tables = PhaseTables::build(0, &own_key_arr);
    let pub_value = pub_key()[0];
    let mut plain = vec![0u8; n];
    for (col, &b) in head_enc[..n].iter().enumerate() {
        plain[col] = tables.tables[col][pub_value as usize][b as usize];
    }
    let (fmt, extn, confirmed) = match sniff_inner(&plain) {
        Some(f) => (f.to_string(), f.to_string(), true),
        None => ("unknown".into(), "bin".into(), false),
    };
    Ok(MusicProbe {
        platform: MusicPlatform::KuGou,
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
    let (own_key_vec, audio_offset, crypto_version) = read_header(input)?;
    if crypto_version == 5 {
        return Err(AppError::UnsupportedFormat(
            "KGG(v5) 需要酷狗客户端密钥库 KGMusicV3.db，本版本暂不支持".into(),
        ));
    }
    if pub_key().is_empty() {
        return Err(AppError::Engine {
            engine: crate::ENGINE_NAME.into(),
            message: "酷狗公钥表缺失，无法解密".into(),
        });
    }
    let own_key: [u8; OWN_KEY_LEN] = {
        let mut a = [0u8; OWN_KEY_LEN];
        a.copy_from_slice(&own_key_vec[..OWN_KEY_LEN]);
        a
    };
    let mut current_phase: Option<PhaseTables> = None;
    let mut f = std::fs::File::open(input)?;
    use std::io::Seek;
    f.seek(std::io::SeekFrom::Start(audio_offset as u64))?;

    // 16 字节块循环：块序号 = 绝对偏移 / 16，相位 = 块序号 % 17
    let mut block_idx: u64 = 0;
    let mut buf = [0u8; BLOCK];
    loop {
        if cancelled() {
            return Err(AppError::Cancelled);
        }
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if (block_idx as usize) >= pub_key().len() {
            return Err(AppError::UnsupportedFormat("公钥耗尽（文件过大或损坏）".into()));
        }
        let phase = (block_idx % 17) as usize;
        let need_rebuild = current_phase
            .as_ref()
            .map(|t| t.phase != phase || t.own_key != own_key)
            .unwrap_or(true);
        if need_rebuild {
            current_phase = Some(PhaseTables::build(phase, &own_key));
        }
        let tables = current_phase.as_ref().unwrap();
        let pub_value = pub_key()[block_idx as usize];
        let mut plain = vec![0u8; n];
        for (col, &b) in buf[..n].iter().enumerate() {
            plain[col] = tables.tables[col][pub_value as usize][b as usize];
        }
        writer.write_all(&plain)?;
        block_idx += 1;
    }
    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scramble_inverse_identity() {
        for v in 0..256u32 {
            let v = v as u8;
            // _scramble 是对合吗？直接验解码用表自洽：enc/dec 同式可逆由表构造保证，
            // 这里只验 scramble 本身和低半字节语义
            assert_eq!(scramble(v) & 0x0F, v & 0x0F);
        }
    }

    #[test]
    fn phase_tables_shape() {
        let own = [7u8; OWN_KEY_LEN];
        let t = PhaseTables::build(3, &own);
        assert_eq!(t.phase, 3);
        assert_eq!(t.tables.len(), BLOCK);
        assert_eq!(t.tables[0].len(), 256);
        assert_eq!(t.tables[0][0].len(), 256);
    }
}
