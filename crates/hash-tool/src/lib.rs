//! 哈希工具（其他工具分类）：MD5/SHA-1/SHA-256/SHA-512/BLAKE3，流式读取。

use fw_error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256, Sha512};
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Algo {
    Md5,
    Sha1,
    Sha256,
    Sha512,
    Blake3,
}

impl Algo {
    pub fn name(&self) -> &'static str {
        match self {
            Algo::Md5 => "md5",
            Algo::Sha1 => "sha1",
            Algo::Sha256 => "sha256",
            Algo::Sha512 => "sha512",
            Algo::Blake3 => "blake3",
        }
    }
    pub fn from_str(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "md5" => Some(Algo::Md5),
            "sha1" | "sha-1" => Some(Algo::Sha1),
            "sha256" | "sha-256" => Some(Algo::Sha256),
            "sha512" | "sha-512" => Some(Algo::Sha512),
            "blake3" => Some(Algo::Blake3),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HashResult {
    pub path: String,
    pub algo: String,
    pub hex: String,
    pub size_bytes: u64,
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 流式算单个哈希（64KB 缓冲，大文件不全量进内存）。`cancelled` 返回 true 则中止。
pub fn hash_file(
    path: &Path,
    algo: Algo,
    cancelled: &dyn Fn() -> bool,
) -> AppResult<HashResult> {
    if !path.exists() {
        return Err(AppError::FileNotFound(path.to_path_buf()));
    }
    let mut f = std::fs::File::open(path)?;
    let mut buf = [0u8; 64 * 1024];
    let mut size: u64 = 0;

    // 不同算法的状态机放在 match 内各自跑完，避免泛型复杂度。
    let hex = match algo {
        Algo::Md5 => {
            let mut h = md5::Md5::new();
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 { break; }
                if cancelled() { return Err(AppError::Cancelled); }
                h.update(&buf[..n]); size += n as u64;
            }
            to_hex(&h.finalize())
        }
        Algo::Sha1 => {
            let mut h = sha1::Sha1::new();
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 { break; }
                if cancelled() { return Err(AppError::Cancelled); }
                h.update(&buf[..n]); size += n as u64;
            }
            to_hex(&h.finalize())
        }
        Algo::Sha256 => {
            let mut h = Sha256::new();
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 { break; }
                if cancelled() { return Err(AppError::Cancelled); }
                h.update(&buf[..n]); size += n as u64;
            }
            to_hex(&h.finalize())
        }
        Algo::Sha512 => {
            let mut h = Sha512::new();
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 { break; }
                if cancelled() { return Err(AppError::Cancelled); }
                h.update(&buf[..n]); size += n as u64;
            }
            to_hex(&h.finalize())
        }
        Algo::Blake3 => {
            let mut h = blake3::Hasher::new();
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 { break; }
                if cancelled() { return Err(AppError::Cancelled); }
                h.update(&buf[..n]); size += n as u64;
            }
            h.finalize().to_hex().to_string()
        }
    };

    Ok(HashResult {
        path: path.to_string_lossy().into_owned(),
        algo: algo.name().to_string(),
        hex,
        size_bytes: size,
    })
}

/// 一次算全部五种（共用一次读入？为省内存仍顺序五遍读；大文件场景 UI 只请求需要的算法）。
pub fn hash_all(path: &Path) -> AppResult<Vec<HashResult>> {
    let mut out = Vec::new();
    for a in [Algo::Md5, Algo::Sha1, Algo::Sha256, Algo::Sha512, Algo::Blake3] {
        out.push(hash_file(path, a, &|| false)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static SAMPLE_COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn sample(label: &str) -> std::path::PathBuf {
        let n = SAMPLE_COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join("fw_hash_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(format!("abc-{}-{}-{}.txt", label, std::process::id(), n));
        std::fs::File::create(&p).unwrap().write_all(b"abc").unwrap();
        p
    }

    #[test]
    fn known_vectors_abc() {
        let p = sample("known_vectors_abc");
        // 标准测试向量（"abc"）
        assert_eq!(hash_file(&p, Algo::Md5, &|| false).unwrap().hex,
            "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(hash_file(&p, Algo::Sha1, &|| false).unwrap().hex,
            "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hash_file(&p, Algo::Sha256, &|| false).unwrap().hex,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hash_file(&p, Algo::Sha512, &|| false).unwrap().hex,
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f");
        assert_eq!(hash_file(&p, Algo::Blake3, &|| false).unwrap().hex,
            "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85");
    }

    #[test]
    fn missing_file_and_cancel() {
        assert!(hash_file(Path::new("nope_404.bin"), Algo::Sha256, &|| false).is_err());
        let p = sample("missing_file_and_cancel");
        assert!(matches!(
            hash_file(&p, Algo::Sha256, &|| true),
            Err(AppError::Cancelled)
        ));
    }
}
