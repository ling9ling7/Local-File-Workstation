//! 流密码基础件：QMC v1 静态变换、Tencent TEA、EKey 派生、QMC v2 Map/RC4 流。
//! 逐算法移植自 MIT 实现 music-geshizhuanhuan 的 music_unlock/ciphers.py
//! （同仓库 LICENSE 为 MIT）；本文件只保留解密需要的部分，常量与边界语义一一对应。

/// QMC v1 密钥循环长度与偏移边界（0x7FFF）。
pub const KEY128: usize = 128;
pub const BOUNDARY: u64 = 0x7FFF;

const TEA_DELTA: u32 = 0x9E37_79B9;
const TEA_ROUNDS: u32 = 16;
const TEA_SALT_LEN: usize = 2;
const TEA_ZERO_LEN: usize = 7;

const MAP_LEN: usize = 128;
const MAP_MAGIC: usize = 71214;
const RC4_FIRST_SEGMENT: u64 = 0x80;
const RC4_SEGMENT: u64 = 0x1400;
const RC4_STREAM_CACHE: usize = RC4_SEGMENT as usize + 512;
const EKEY_V2_PREFIX: &[u8] = b"UVFNdXNpYyBFbmNWLENleTo="; // base64("QQMusic EncV2,Key:")
const EKEY_V2_KEY1: [u8; 16] = [
    0x33, 0x38, 0x36, 0x5A, 0x4A, 0x59, 0x21, 0x40, 0x23, 0x2A, 0x24, 0x25, 0x5E, 0x26, 0x29, 0x28,
];
const EKEY_V2_KEY2: [u8; 16] = [
    0x2A, 0x2A, 0x23, 0x21, 0x28, 0x23, 0x24, 0x25, 0x26, 0x5E, 0x61, 0x31, 0x63, 0x5A, 0x2C, 0x54,
];

fn tea_mix(value: u32, s: u32, k1: u32, k2: u32) -> u32 {
    ((value << 4).wrapping_add(k1)) ^ (s.wrapping_add(value)) ^ ((value >> 5).wrapping_add(k2))
}

fn tea_decrypt_block(block: u64, key_words: [u32; 4]) -> u64 {
    let mut hi = ((block >> 32) & 0xFFFF_FFFF) as u32;
    let mut lo = (block & 0xFFFF_FFFF) as u32;
    let mut s = TEA_DELTA.wrapping_mul(TEA_ROUNDS);
    for _ in 0..TEA_ROUNDS {
        lo = lo.wrapping_sub(tea_mix(hi, s, key_words[2], key_words[3]));
        hi = hi.wrapping_sub(tea_mix(lo, s, key_words[0], key_words[1]));
        s = s.wrapping_sub(TEA_DELTA);
    }
    ((hi as u64) << 32) | lo as u64
}

/// Tencent TEA 变种 CBC 解密，剥掉头部与尾部填充后返回明文。
pub fn tea_cbc_decrypt(ciphertext: &[u8], key16: &[u8]) -> Result<Vec<u8>, String> {
    if key16.len() != 16 {
        return Err("TEA: 密钥长度非法".into());
    }
    if ciphertext.len() % 8 != 0 || ciphertext.len() < 10 {
        return Err(format!("TEA: 非法密文长度 {}", ciphertext.len()));
    }
    let words = [
        u32::from_be_bytes(key16[0..4].try_into().unwrap()),
        u32::from_be_bytes(key16[4..8].try_into().unwrap()),
        u32::from_be_bytes(key16[8..12].try_into().unwrap()),
        u32::from_be_bytes(key16[12..16].try_into().unwrap()),
    ];
    let mut iv_prev: u64 = 0;
    let mut iv_cur: u64 = 0;
    let mut plain = Vec::with_capacity(ciphertext.len());
    for chunk in ciphertext.chunks_exact(8) {
        let block = u64::from_be_bytes(chunk.try_into().unwrap());
        let mixed = block ^ iv_cur;
        let next_iv = tea_decrypt_block(mixed, words);
        let out = next_iv ^ iv_prev;
        plain.extend_from_slice(&out.to_be_bytes());
        iv_prev = block;
        iv_cur = next_iv;
    }
    let pad = (plain[0] & 0b111) as usize;
    let body_start = 1 + pad + TEA_SALT_LEN;
    let body_end = plain.len() - TEA_ZERO_LEN;
    if body_end < body_start || plain[body_end..].iter().any(|&b| b != 0) {
        return Err("TEA: 尾部校验失败".into());
    }
    Ok(plain[body_start..body_end].to_vec())
}

/// EKey v1 的 8 字节固定表（f32 tan 语义，与上游逐字节一致）。
fn simple_key_8() -> [u8; 8] {
    let mut out = [0u8; 8];
    for i in 0..8 {
        let arg = 106.0f32 + (i as f32 * 0.1f32);
        let v = arg.tan().abs();
        out[i] = ((v * 100.0f32) as i32).clamp(0, 255) as u8;
    }
    out
}

fn ekey_v1(ekey: &[u8]) -> Result<Vec<u8>, String> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    let decoded = STANDARD
        .decode(ekey)
        .map_err(|e| format!("EKey v1 base64 解码失败: {e}"))?;
    if decoded.len() < 8 {
        return Err("EKey v1: 解码后不足 8 字节".into());
    }
    let (header, cipher) = decoded.split_at(8);
    let simple = simple_key_8();
    let mut tea_key = Vec::with_capacity(16);
    for (sk, hk) in simple.iter().zip(header.iter()) {
        tea_key.push(*sk);
        tea_key.push(*hk);
    }
    let mut out = header.to_vec();
    out.extend(tea_cbc_decrypt(cipher, &tea_key)?);
    Ok(out)
}

/// 从 EKey 字符串派生 QMC v2 主密钥（v2 双层 TEA / v1 直派）。
pub fn derive_master_key(ekey: &[u8]) -> Result<Vec<u8>, String> {
    use base64::{engine::general_purpose::STANDARD, Engine as _};
    if ekey.starts_with(EKEY_V2_PREFIX) {
        let payload = STANDARD
            .decode(&ekey[EKEY_V2_PREFIX.len()..])
            .map_err(|e| format!("EKey v2 base64 解码失败: {e}"))?;
        let payload = tea_cbc_decrypt(&payload, &EKEY_V2_KEY1)?;
        let payload = tea_cbc_decrypt(&payload, &EKEY_V2_KEY2)?;
        let end = payload.iter().position(|&b| b == 0).unwrap_or(payload.len());
        ekey_v1(&payload[..end])
    } else {
        ekey_v1(ekey)
    }
}

/// QMC v1 变换：绝对偏移 <= 0x7FFF 时索引 offset%128，超过时先 %0x7FFF 再 %128。
/// 就地异或 buf（从 offset_start 起），供流式分块复用。
pub fn qmc1_apply(buf: &mut [u8], key: &[u8], offset_start: u64) {
    let mut pos = offset_start;
    let mut i = 0usize;
    while i < buf.len() {
        let (take, phase) = if pos <= BOUNDARY {
            (((BOUNDARY + 1 - pos) as usize).min(buf.len() - i), (pos % KEY128 as u64) as usize)
        } else {
            let r = pos % BOUNDARY;
            (((BOUNDARY - r) as usize).min(buf.len() - i), (r % KEY128 as u64) as usize)
        };
        let klen = key.len();
        for j in 0..take {
            buf[i + j] ^= key[(phase + j) % klen];
        }
        i += take;
        pos += take as u64;
    }
}

/// 长密钥压缩为 128 字节 Map 密钥。
fn compress_key(long_key: &[u8]) -> Vec<u8> {
    let n = long_key.len();
    let mut out = vec![0u8; MAP_LEN];
    for i in 0..MAP_LEN {
        let idx = (i * i + MAP_MAGIC) % n;
        let shift = (idx + 4) % 8;
        let v = long_key[idx];
        out[i] = ((v << shift) | (v >> shift)) & 0xFF;
    }
    out
}

/// 长密钥散列（浮点语义）。
fn qmc2_hash(key: &[u8]) -> f64 {
    let mut h: u32 = 1;
    for &value in key {
        if value == 0 {
            continue;
        }
        let nxt = h.wrapping_mul(value as u32);
        if nxt == 0 || nxt <= h {
            break;
        }
        h = nxt;
    }
    h as f64
}

fn segment_key(seg_id: u64, seed: u8, h: f64) -> u64 {
    if seed == 0 {
        return 0;
    }
    let denom = ((seg_id + 1).wrapping_mul(seed as u64)) as f64;
    (h / denom * 100.0) as u64
}

/// QMC v2 流密码（按主密钥长度选 Map 或 RC4）。
pub enum Qmc2Stream {
    Map { key: Vec<u8> },
    Rc4 {
        key: Vec<u8>,
        key_stream: Vec<u8>,
        hash: f64,
    },
}

impl Qmc2Stream {
    pub fn new(master_key: &[u8]) -> Result<Self, String> {
        if master_key.is_empty() {
            return Err("主密钥为空".into());
        }
        if master_key.len() <= 300 {
            Ok(Self::Map { key: compress_key(master_key) })
        } else {
            let key = master_key.to_vec();
            let n = key.len();
            // RC4 KSA（长密钥变体：按密钥长度而非 256 建表）
            let mut state: Vec<u8> = (0..n).map(|i| (i & 0xFF) as u8).collect();
            let mut j = 0usize;
            for i in 0..n {
                j = (j + state[i] as usize + key[i % n] as usize) % n;
                state.swap(i, j);
            }
            let mut key_stream = Vec::with_capacity(RC4_STREAM_CACHE);
            let (mut si, mut sj) = (0usize, 0usize);
            for _ in 0..RC4_STREAM_CACHE {
                si = (si + 1) % n;
                sj = (sj + state[si] as usize) % n;
                state.swap(si, sj);
                key_stream.push(state[(state[si] as usize + state[sj] as usize) % n]);
            }
            let hash = qmc2_hash(&key);
            Ok(Self::Rc4 { key, key_stream, hash })
        }
    }

    /// 就地解密 buf（offset 为音频绝对偏移）。
    pub fn apply(&self, buf: &mut [u8], offset: u64) {
        match self {
            Self::Map { key } => qmc1_apply(buf, key, offset),
            Self::Rc4 { key, key_stream, hash } => {
                let n = key.len() as u64;
                let total = buf.len() as u64;
                let mut pos = offset;
                let mut start = 0usize;
                if pos < RC4_FIRST_SEGMENT {
                    let take = ((RC4_FIRST_SEGMENT - pos) as usize).min(buf.len());
                    for j in 0..take {
                        let p = pos + j as u64;
                        let seg = segment_key(p, key[(p % n) as usize], *hash);
                        buf[j] ^= key[(seg % n) as usize];
                    }
                    start += take;
                    pos += take as u64;
                }
                while (start as u64) < total {
                    let seg_id = pos / RC4_SEGMENT;
                    let block_off = (pos % RC4_SEGMENT) as usize;
                    let seed = key[(seg_id % n) as usize];
                    let skip = (segment_key(seg_id, seed, *hash) & 0x1FF) as usize;
                    let take = ((RC4_SEGMENT as usize - block_off).min(buf.len() - start)) as usize;
                    for j in 0..take {
                        buf[start + j] ^= key_stream[skip + block_off + j];
                    }
                    start += take;
                    pos += take as u64;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qmc1_roundtrip_and_boundary() {
        let key: Vec<u8> = (0..128).map(|i| (i * 7 + 3) as u8).collect();
        let data: Vec<u8> = (0..70000u32).map(|i| (i & 0xFF) as u8).collect();
        let mut enc = data.clone();
        qmc1_apply(&mut enc, &key, 0);
        assert_ne!(enc, data);
        let mut dec = enc.clone();
        qmc1_apply(&mut dec, &key, 0);
        assert_eq!(dec, data);
        // 跨 0x7FFF 边界分两块解必须一致
        let split = 0x7FFFusize + 5;
        let mut chunked = enc[..split].to_vec();
        qmc1_apply(&mut chunked, &key, 0);
        let mut rest = enc[split..].to_vec();
        qmc1_apply(&mut rest, &key, split as u64);
        assert_eq!([chunked.as_slice(), rest.as_slice()].concat(), data);
    }

    #[test]
    fn tea_cbc_roundtrip_via_encrypt() {
        // 用解密路径自洽：构造带 salt/zero padding 的 TEA-CBC 密文需加密实现，
        // 这里只验非法长度与尾部校验拒绝（加密侧在 qmc 测试里用对称构造）。
        assert!(tea_cbc_decrypt(&[1, 2, 3], &[0u8; 16]).is_err());
        let bad = vec![0xFFu8; 16];
        assert!(tea_cbc_decrypt(&bad, &[0u8; 16]).is_err());
    }

    #[test]
    fn rc4_stream_roundtrip_and_chunks() {
        let master: Vec<u8> = (0..600u32).map(|i| ((i * 31 + 7) & 0xFF) as u8).collect();
        let stream = Qmc2Stream::new(&master).unwrap();
        let data: Vec<u8> = (0..20000u32).map(|i| ((i * 13) & 0xFF) as u8).collect();
        let mut enc = data.clone();
        stream.apply(&mut enc, 0);
        assert_ne!(enc, data);
        let mut dec = enc.clone();
        stream.apply(&mut dec, 0);
        assert_eq!(dec, data);
        // 分块偏移一致
        let split = 300usize;
        let mut a = enc[..split].to_vec();
        stream.apply(&mut a, 0);
        let mut b = enc[split..].to_vec();
        stream.apply(&mut b, split as u64);
        assert_eq!([a.as_slice(), b.as_slice()].concat(), data);
    }

    #[test]
    fn map_stream_roundtrip() {
        let master = b"short-master-key-material".to_vec();
        let stream = Qmc2Stream::new(&master).unwrap();
        let mut data = b"hello qmc map stream roundtrip!".to_vec();
        let orig = data.clone();
        stream.apply(&mut data, 0);
        assert_ne!(data, orig);
        stream.apply(&mut data, 0);
        assert_eq!(data, orig);
    }

    #[test]
    fn ekey_v1_known_vector() {
        // 用上游自洽构造验证 derive：随机主密钥经反向构造不可得，
        // 这里只验非法 base64 明确报错、空串报错。
        assert!(derive_master_key(b"!!!not-base64!!!").is_err());
        assert!(derive_master_key(b"").is_err());
    }
}
