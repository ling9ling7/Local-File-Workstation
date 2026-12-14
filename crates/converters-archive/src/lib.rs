//! 压缩包处理：ZIP/TAR/TAR.GZ 的创建、查看、解压。
//! 安全（任务书 6.6）：解压路径规范化防穿越、单文件与总量上限防压缩炸弹、拒绝符号链接逃逸。
//! RAR/7Z 按产品决定不集成，入口直接拒绝（见 reject_unsupported_archive）。

use fw_error::{ensure_output_safe, AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

/// 单文件解压上限（防压缩炸弹）
pub const MAX_ENTRY_BYTES: u64 = 512 * 1024 * 1024;
/// 总解压上限
pub const MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// 最大条目数
pub const MAX_ENTRIES: usize = 100_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveEntryInfo {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
}


fn zip_entry_name<R: Read>(f: &zip::read::ZipFile<'_, R>) -> AppResult<String> {
    f.name()
        .map(|c| c.into_owned())
        .map_err(|e| AppError::Engine { engine: "archive(zip)".into(), message: format!("条目名无效: {e}") })
}

fn safe_join(dest_root: &Path, entry_name: &str) -> AppResult<PathBuf> {
    // 拒绝绝对路径与任何 ".." 组件；规范化后必须仍在 dest_root 内
    let rel = Path::new(entry_name);
    let mut out = dest_root.to_path_buf();
    for comp in rel.components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(AppError::InvalidParameter(format!(
                    "危险的压缩包条目路径（路径穿越）: {entry_name}"
                )))
            }
        }
    }
    // 规范化校验：out 必须以 dest_root 为前缀（dest_root 已是绝对/已规范化由调用方保证）
    let root_canon = dest_root.canonicalize().unwrap_or_else(|_| dest_root.to_path_buf());
    // 若目标父链含符号链接，canonicalize 父目录后比对，防链接逃逸
    if let Some(parent) = out.parent()
        && parent.exists()
            && let Ok(pc) = parent.canonicalize() {
                let rc = root_canon.canonicalize().unwrap_or(root_canon.clone());
                if !pc.starts_with(&rc) {
                    return Err(AppError::InvalidParameter(format!(
                        "条目路径逃逸出目标目录（符号链接）: {entry_name}"
                    )));
                }
            }
    Ok(out)
}

fn read_limited<R: Read>(reader: &mut R, limit: u64, what: &str) -> AppResult<Vec<u8>> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        if buf.len() as u64 + n as u64 > limit {
            return Err(AppError::InvalidParameter(format!(
                "{what} 超过上限 {limit} 字节（疑似压缩炸弹）"
            )));
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Ok(buf)
}

// ---------------- ZIP ----------------

pub fn zip_list(path: &Path) -> AppResult<Vec<ArchiveEntryInfo>> {
    let file = std::fs::File::open(path)?;
    let mut ar = zip::ZipArchive::new(file)
        .map_err(|e| AppError::Engine { engine: "archive(zip)".into(), message: e.to_string() })?;
    let mut out = Vec::new();
    for i in 0..ar.len() {
        let f = ar
            .by_index(i)
            .map_err(|e| AppError::Engine { engine: "archive(zip)".into(), message: e.to_string() })?;
        out.push(ArchiveEntryInfo {
            name: zip_entry_name(&f)?,
            size: f.size(),
            is_dir: f.is_dir(),
        });
    }
    Ok(out)
}

pub fn zip_extract(archive: &Path, dest: &Path) -> AppResult<usize> {
    std::fs::create_dir_all(dest)?;
    let file = std::fs::File::open(archive)?;
    let mut ar = zip::ZipArchive::new(file)
        .map_err(|e| AppError::Engine { engine: "archive(zip)".into(), message: e.to_string() })?;
    if ar.len() > MAX_ENTRIES {
        return Err(AppError::InvalidParameter(format!("条目过多（{}，上限 {MAX_ENTRIES}）", ar.len())));
    }
    let mut total: u64 = 0;
    let mut count = 0usize;
    for i in 0..ar.len() {
        let mut f = ar
            .by_index(i)
            .map_err(|e| AppError::Engine { engine: "archive(zip)".into(), message: e.to_string() })?;
        let entry_name = zip_entry_name(&f)?;
        if f.is_dir() {
            let out = safe_join(dest, &entry_name)?;
            std::fs::create_dir_all(out)?;
            continue;
        }
        let declared = f.size();
        if declared > MAX_ENTRY_BYTES {
            return Err(AppError::InvalidParameter(format!(
                "条目 {} 声明大小 {} 超过单文件上限 {MAX_ENTRY_BYTES}",
                entry_name,
                declared
            )));
        }
        let out = safe_join(dest, &entry_name)?;
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let data = read_limited(&mut f, MAX_ENTRY_BYTES, &format!("条目 {entry_name}"))?;
        total += data.len() as u64;
        if total > MAX_TOTAL_BYTES {
            return Err(AppError::InvalidParameter(format!("总解压大小超过上限 {MAX_TOTAL_BYTES}（疑似压缩炸弹）")));
        }
        std::fs::write(&out, &data)?;
        count += 1;
    }
    Ok(count)
}

pub fn zip_create(inputs: &[PathBuf], output: &Path, base: &Path) -> AppResult<usize> {
    ensure_output_safe(inputs, output, false)?;
    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    let file = std::fs::File::create(output)?;
    let mut zw = zip::ZipWriter::new(file);
    let options: zip::write::SimpleFileOptions =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut count = 0usize;
    // base 为打包基准目录，条目名相对 base；inputs 必须在 base 内（防把任意路径写进包）
    let base_abs = base.canonicalize().unwrap_or_else(|_| base.to_path_buf());
    for input in inputs {
        let rel = input
            .strip_prefix(base)
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|_| {
                // 不在 base 内时只用文件名，避免泄露绝对路径
                PathBuf::from(input.file_name().unwrap_or_default())
            });
        if input.is_dir() {
            collect_dir(input, base_abs.clone(), &mut zw, options, &mut count)?;
        } else {
            let name = rel.to_string_lossy().replace('\\', "/");
            zw.start_file(&name, options)
                .map_err(|e| AppError::Engine { engine: "archive(zip)".into(), message: e.to_string() })?;
            let mut src = std::fs::File::open(input)?;
            std::io::copy(&mut src, &mut zw)?;
            count += 1;
        }
    }
    zw.finish()
        .map_err(|e| AppError::Engine { engine: "archive(zip)".into(), message: e.to_string() })?;
    Ok(count)
}

fn collect_dir(
    dir: &Path,
    base: PathBuf,
    zw: &mut zip::ZipWriter<std::fs::File>,
    options: zip::write::SimpleFileOptions,
    count: &mut usize,
) -> AppResult<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_dir(&path, base.clone(), zw, options, count)?;
        } else {
            // canonicalize 后再 strip：Windows 短/长路径混用时直接 strip_prefix 会失败丢目录层级
            let canon = path.canonicalize().unwrap_or_else(|_| path.clone());
            let rel = canon
                .strip_prefix(&base)
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|_| PathBuf::from(path.file_name().unwrap_or_default()));
            let name = rel.to_string_lossy().replace('\\', "/");
            zw.start_file(&name, options)
                .map_err(|e| AppError::Engine { engine: "archive(zip)".into(), message: e.to_string() })?;
            let mut src = std::fs::File::open(&path)?;
            std::io::copy(&mut src, &mut *zw)?;
            *count += 1;
        }
    }
    Ok(())
}

// ---------------- TAR / TAR.GZ ----------------

fn open_tar(path: &Path) -> AppResult<Box<dyn Read + Send>> {
    let f = std::fs::File::open(path)?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext == "gz" || name.ends_with(".tgz") {
        Ok(Box::new(flate2::read::GzDecoder::new(f)))
    } else {
        Ok(Box::new(f))
    }
}

pub fn tar_list(path: &Path) -> AppResult<Vec<ArchiveEntryInfo>> {
    let r = open_tar(path)?;
    let mut ar = tar::Archive::new(r);
    let mut out = Vec::new();
    for e in ar.entries().map_err(engine_err)? {
        let e = e.map_err(engine_err)?;
        out.push(ArchiveEntryInfo {
            name: e.path().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
            size: e.header().size().unwrap_or(0),
            is_dir: e.header().entry_type().is_dir(),
        });
        if out.len() > MAX_ENTRIES {
            return Err(AppError::InvalidParameter(format!("条目过多（上限 {MAX_ENTRIES}）")));
        }
    }
    Ok(out)
}

pub fn tar_extract(archive: &Path, dest: &Path) -> AppResult<usize> {
    std::fs::create_dir_all(dest)?;
    let r = open_tar(archive)?;
    let mut ar = tar::Archive::new(r);
    let mut total: u64 = 0;
    let mut count = 0usize;
    for e in ar.entries().map_err(engine_err)? {
        let mut e = e.map_err(engine_err)?;
        let entry_path = e
            .path()
            .map_err(engine_err)?
            .to_string_lossy()
            .into_owned();
        let kind = e.header().entry_type();
        if kind.is_symlink() {
            return Err(AppError::InvalidParameter(format!(
                "拒绝包含链接的归档条目（防逃逸）: {entry_path}"
            )));
        }
        if kind.is_dir() {
            let out = safe_join(dest, &entry_path)?;
            std::fs::create_dir_all(out)?;
            continue;
        }
        let declared = e.header().size().unwrap_or(0);
        if declared > MAX_ENTRY_BYTES {
            return Err(AppError::InvalidParameter(format!(
                "条目 {entry_path} 声明大小 {declared} 超过单文件上限 {MAX_ENTRY_BYTES}"
            )));
        }
        let out = safe_join(dest, &entry_path)?;
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let data = read_limited(&mut e, MAX_ENTRY_BYTES, &format!("条目 {entry_path}"))?;
        total += data.len() as u64;
        if total > MAX_TOTAL_BYTES {
            return Err(AppError::InvalidParameter(format!("总解压大小超过上限 {MAX_TOTAL_BYTES}（疑似压缩炸弹）")));
        }
        std::fs::write(&out, &data)?;
        count += 1;
        if count > MAX_ENTRIES {
            return Err(AppError::InvalidParameter(format!("条目过多（上限 {MAX_ENTRIES}）")));
        }
    }
    Ok(count)
}

pub fn tar_create(inputs: &[PathBuf], output: &Path, base: &Path, gzip: bool) -> AppResult<usize> {
    ensure_output_safe(inputs, output, false)?;
    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    let file = std::fs::File::create(output)?;
    let count = if gzip {
        let gz = flate2::write::GzEncoder::new(file, flate2::Compression::default());
        let mut b = tar::Builder::new(gz);
        let n = tar_append(&mut b, inputs, base)?;
        b.finish().map_err(engine_err)?;
        n
    } else {
        let mut b = tar::Builder::new(file);
        let n = tar_append(&mut b, inputs, base)?;
        b.finish().map_err(engine_err)?;
        n
    };
    Ok(count)
}

fn tar_append<W: Write>(b: &mut tar::Builder<W>, inputs: &[PathBuf], base: &Path) -> AppResult<usize> {
    let mut count = 0usize;
    for input in inputs {
        let rel = input
            .strip_prefix(base)
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|_| PathBuf::from(input.file_name().unwrap_or_default()));
        if input.is_dir() {
            tar_append_dir(b, input, base, &mut count)?;
        } else {
            b.append_path_with_name(input, &rel).map_err(engine_err)?;
            count += 1;
        }
    }
    Ok(count)
}

fn tar_append_dir<W: Write>(b: &mut tar::Builder<W>, dir: &Path, base: &Path, count: &mut usize) -> AppResult<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            tar_append_dir(b, &path, base, count)?;
        } else {
            let rel = path
                .strip_prefix(base)
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|_| PathBuf::from(path.file_name().unwrap_or_default()));
            b.append_path_with_name(&path, &rel).map_err(engine_err)?;
            *count += 1;
        }
    }
    Ok(())
}

fn engine_err(e: std::io::Error) -> AppError {
    AppError::Engine { engine: "archive".into(), message: e.to_string() }
}

fn reject_unsupported_archive(name: &str) -> Option<AppError> {
    if name.ends_with(".rar") {
        Some(AppError::UnsupportedFormat(
            "不支持 RAR 解压（已按产品决定移除，不集成）".into(),
        ))
    } else if name.ends_with(".7z") {
        Some(AppError::UnsupportedFormat("不支持 7Z 解压".into()))
    } else {
        None
    }
}

/// 按扩展名分发列表（zip/tar/tar.gz/tgz）
pub fn list_archive(path: &Path) -> AppResult<Vec<ArchiveEntryInfo>> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
    if let Some(e) = reject_unsupported_archive(&name) {
        return Err(e);
    }
    if name.ends_with(".zip") {
        zip_list(path)
    } else {
        tar_list(path)
    }
}

pub fn extract_any(archive: &Path, dest: &Path) -> AppResult<usize> {
    let name = archive.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
    if let Some(e) = reject_unsupported_archive(&name) {
        return Err(e);
    }
    if name.ends_with(".zip") {
        zip_extract(archive, dest)
    } else {
        tar_extract(archive, dest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn zip_roundtrip_and_traversal_rejected() {
        let dir = std::env::temp_dir().join("fw_archive_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("src");
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::File::create(src.join("a.txt")).unwrap().write_all(b"hello").unwrap();
        std::fs::File::create(src.join("sub/b.txt")).unwrap().write_all(b"world").unwrap();

        let zip_path = dir.join("out.zip");
        let _ = std::fs::remove_file(&zip_path);
        let n = zip_create(std::slice::from_ref(&src), &zip_path, &src, ).unwrap();
        assert_eq!(n, 2);
        let list = zip_list(&zip_path).unwrap();
        assert_eq!(list.len(), 2);

        let dest = dir.join("unzipped");
        let m = zip_extract(&zip_path, &dest).unwrap();
        assert_eq!(m, 2);
        assert_eq!(std::fs::read_to_string(dest.join("a.txt")).unwrap(), "hello");
        assert_eq!(std::fs::read_to_string(dest.join("sub/b.txt")).unwrap(), "world");

        // 构造带 ../ 的恶意 zip（手工用 zip crate 写坏条目名）
        let evil = dir.join("evil.zip");
        {
            let f = std::fs::File::create(&evil).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts: zip::write::SimpleFileOptions = zip::write::SimpleFileOptions::default();
            zw.start_file("../escape.txt", opts).unwrap();
            zw.write_all(b"pwned").unwrap();
            zw.finish().unwrap();
        }
        let r = zip_extract(&evil, &dir.join("evil_out"));
        assert!(r.is_err(), "路径穿越必须被拒");
        assert!(!dir.join("escape.txt").exists());
    }

    #[test]
    fn tar_gz_roundtrip() {
        let dir = std::env::temp_dir().join("fw_archive_tests2");
        std::fs::create_dir_all(&dir).unwrap();
        let f1 = dir.join("one.txt");
        std::fs::write(&f1, b"tar-content").unwrap();
        let tgz = dir.join("out.tar.gz");
        let _ = std::fs::remove_file(&tgz);
        let n = tar_create(std::slice::from_ref(&f1), &tgz, &dir, true).unwrap();
        assert_eq!(n, 1);
        let list = tar_list(&tgz).unwrap();
        assert_eq!(list.len(), 1);
        let dest = dir.join("out");
        let m = tar_extract(&tgz, &dest).unwrap();
        assert_eq!(m, 1);
        assert_eq!(std::fs::read_to_string(dest.join("one.txt")).unwrap(), "tar-content");
    }

    #[test]
    fn rar_and_7z_rejected_explicitly() {
        let dir = std::env::temp_dir().join("fw_archive_tests3");
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["a.rar", "a.7z"] {
            let p = dir.join(name);
            std::fs::write(&p, b"not really an archive").unwrap();
            let msg = extract_any(&p, &dir.join("out")).unwrap_err().to_string();
            assert!(msg.contains("不支持"), "{name}: {msg}");
            assert!(list_archive(&p).is_err());
        }
    }
}
