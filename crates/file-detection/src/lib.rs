//! 文件识别（Core 层）：签名优先、扩展名兜底，给出依据与可信度。

use fw_error::{AppResult, Category};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedFile {
    pub path: String,
    pub extension: Option<String>,
    /// 规范格式名，如 png/jpeg/pdf/zip
    pub detected_format: String,
    pub mime: String,
    pub category: Category,
    /// signature / extension / signature+extension
    pub basis: String,
    /// 0.0..1.0，签名命中=1.0，扩展名兜底=0.6，扩展名与签名不一致取签名且 confidence=0.85
    pub confidence: f64,
    pub size_bytes: u64,
}

fn mime_for(ext: &str) -> &'static str {
    match ext {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "avif" => "image/avif",
        "heic" | "heif" => "image/heic",
        "mp3" => "audio/mpeg",
        "ncm" => "audio/x-ncm",
        "qmc0" | "qmc1" | "qmc2" | "qmc3" | "qmc4" | "qmc6" | "qmc8" | "qmcflac"
        | "qmcogg" | "mflac" | "mflac0" | "mgg" | "mgg0" | "mgg1" | "mggl" | "mmp4"
        | "tkm" | "bkcmp3" | "bkcm4a" | "bkcflac" | "bkcwav" | "bkcape" | "bkcogg"
        | "bkcwma" | "666c6163" | "6d7033" | "6f6767" | "6d3461" | "776176" => {
            "audio/x-qqmusic"
        }
        "kgm" | "kgma" | "vpr" | "kgg" => "audio/x-kugou",
        "kwm" => "audio/x-kuwo",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "ogg" => "audio/ogg",
        "opus" => "audio/opus",
        "m4a" => "audio/mp4",
        "mp4" => "video/mp4",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "webm" => "video/webm",
        "flv" => "video/x-flv",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "tar" => "application/x-tar",
        "gz" | "tgz" => "application/gzip",
        "7z" => "application/x-7z-compressed",
        "rar" => "application/vnd.rar",
        "json" => "application/json",
        "xml" => "application/xml",
        "csv" => "text/csv",
        "tsv" => "text/tab-separated-values",
        "yaml" | "yml" => "application/yaml",
        "md" => "text/markdown",
        "html" | "htm" => "text/html",
        "txt" => "text/plain",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "odt" => "application/vnd.oasis.opendocument.text",
        "epub" => "application/epub+zip",
        "rtf" => "application/rtf",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn category_for(ext: &str) -> Category {
    match ext {
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "svg" | "ico"
        | "avif" | "heic" | "heif" => Category::Image,
        "mp3" | "ncm" | "wav" | "flac" | "ogg" | "opus" | "m4a" | "aac" | "aiff" | "qmc0"
        | "qmc1" | "qmc2" | "qmc3" | "qmc4" | "qmc6" | "qmc8" | "qmcflac" | "qmcogg" | "mflac"
        | "mflac0" | "mgg" | "mgg0" | "mgg1" | "mggl" | "mmp4" | "tkm" | "bkcmp3" | "bkcm4a"
        | "bkcflac" | "bkcwav" | "bkcape" | "bkcogg" | "bkcwma" | "666c6163" | "6d7033"
        | "6f6767" | "6d3461" | "776176" | "kgm" | "kgma" | "vpr" | "kgg" | "kwm" => {
            Category::Audio
        }
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "flv" | "mpeg" | "mpg" => Category::Video,
        "docx" | "doc" | "xlsx" | "xls" | "pptx" | "ppt" | "odt" | "rtf" | "md" | "html"
        | "htm" | "epub" | "txt" => Category::Document,
        "pdf" => Category::Pdf,
        "zip" | "tar" | "gz" | "tgz" | "7z" | "rar" => Category::Archive,
        "json" | "xml" | "csv" | "tsv" | "yaml" | "yml" => Category::Data,
        "ttf" | "otf" | "woff" | "woff2" => Category::Font,
        _ => Category::Other,
    }
}

/// 读文件头 512B 做签名识别（大文件不全量读）。
fn sniff_signature(path: &std::path::Path) -> Option<(&'static str, &'static str)> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut buf = [0u8; 512];
    let n = f.read(&mut buf).ok()?;
    let h = &buf[..n];
    let starts = |p: &[u8]| h.len() >= p.len() && &h[..p.len()] == p;
    if starts(b"CTENFDAM") {
        Some(("ncm", "audio/x-ncm"))
    } else if starts(&[
        0x7C, 0xD5, 0x32, 0xEB, 0x86, 0x02, 0x7F, 0x4B, 0xA8, 0xAF, 0xA6, 0x8E, 0x0F, 0xFF, 0x99,
        0x14,
    ]) {
        Some(("kgm", "audio/x-kugou"))
    } else if starts(&[
        0x05, 0x28, 0xBC, 0x96, 0xE9, 0xE4, 0x5A, 0x43, 0x91, 0xAA, 0xBD, 0xD0, 0x7A, 0xF5, 0x36,
        0x31,
    ]) {
        Some(("vpr", "audio/x-kugou"))
    } else if starts(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(("png", "image/png"))
    } else if starts(&[0xFF, 0xD8, 0xFF]) {
        Some(("jpeg", "image/jpeg"))
    } else if starts(b"GIF8") {
        Some(("gif", "image/gif"))
    } else if starts(b"BM") {
        Some(("bmp", "image/bmp"))
    } else if starts(b"%PDF") {
        Some(("pdf", "application/pdf"))
    } else if starts(&[0x50, 0x4B, 0x03, 0x04]) {
        Some(("zip", "application/zip"))
    } else if starts(&[0x1F, 0x8B]) {
        Some(("gzip", "application/gzip"))
    } else if starts(b"7z\xBC\xAF\x27\x1C") {
        Some(("7z", "application/x-7z-compressed"))
    } else if starts(&[0x52, 0x61, 0x72, 0x21]) {
        // Rar!
        Some(("rar", "application/vnd.rar"))
    } else if starts(b"RIFF") && h.len() > 11 && &h[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else if starts(b"RIFF") && h.len() > 11 && &h[8..12] == b"WAVE" {
        Some(("wav", "audio/wav"))
    } else if starts(b"fLaC") {
        Some(("flac", "audio/flac"))
    } else if starts(b"ID3") || (h.len() > 1 && h[0] == 0xFF && (h[1] & 0xE0) == 0xE0) {
        Some(("mp3", "audio/mpeg"))
    } else if starts(b"OggS") {
        Some(("ogg", "audio/ogg"))
    } else if starts(b"\x00\x00\x01\x00") {
        Some(("ico", "image/x-icon"))
    } else {
        None
    }
}

/// QQ 音乐尾标嗅探：v2 尾包以 STag/QTag/musicex 结尾，PcV1Legacy 有小端 EKey 长度。
fn sniff_qq_tail(path: &std::path::Path) -> Option<(&'static str, &'static str)> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path).ok()?;
    let size = f.metadata().ok()?.len();
    if size < 8 {
        return None;
    }
    let tail_len = 1024usize.min(size as usize);
    f.seek(SeekFrom::End(-(tail_len as i64))).ok()?;
    let mut tail = vec![0u8; tail_len];
    f.read_exact(&mut tail).ok()?;
    if tail.ends_with(b"STag") || tail.ends_with(b"QTag") || tail.ends_with(b"musicex\x00") {
        return Some(("mflac", "audio/x-qqmusic"));
    }
    // PcV1Legacy：尾 4 字节小端 EKey 长度 <= 0x500 且 payload 非空
    if tail.len() >= 8 {
        let len = u32::from_le_bytes(tail[tail.len() - 4..].try_into().unwrap()) as usize;
        if len > 0 && len <= 0x500 && tail.len() - 4 >= len {
            let ekey = &tail[tail.len() - 4 - len..tail.len() - 4];
            if !ekey.is_empty()
                && ekey
                    .iter()
                    .all(|&c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/' || c == b'=')
            {
                return Some(("mflac", "audio/x-qqmusic"));
            }
        }
    }
    None
}

fn ext_of(path: &std::path::Path) -> Option<String> {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
}

fn normalize_ext(ext: &str) -> &str {
    match ext {
        "jpg" => "jpeg",
        "tif" => "tiff",
        "htm" => "html",
        "yml" => "yaml",
        other => other,
    }
}

pub fn detect_file(path: &std::path::Path) -> AppResult<DetectedFile> {
    let size = std::fs::metadata(path)?.len();
    let ext = ext_of(path);
    let sig = sniff_signature(path).or_else(|| sniff_qq_tail(path));

    let (format, mime, basis, confidence) = match (&ext, sig) {
        (Some(e), Some((sf, sm))) => {
            let ne = normalize_ext(e);
            if ne == sf || (ne == "jpeg" && sf == "jpeg") {
                (sf.to_string(), sm.to_string(), "signature+extension".to_string(), 1.0)
            } else {
                // 签名与扩展名不一致：信签名，提示可信度折损
                (sf.to_string(), sm.to_string(), "signature".to_string(), 0.85)
            }
        }
        (None, Some((sf, sm))) => (sf.to_string(), sm.to_string(), "signature".to_string(), 1.0),
        (Some(e), None) => {
            let ne = normalize_ext(e);
            (ne.to_string(), mime_for(ne).to_string(), "extension".to_string(), 0.6)
        }
        (None, None) => (
            "unknown".to_string(),
            "application/octet-stream".to_string(),
            "none".to_string(),
            0.0,
        ),
    };

    let category = category_for(&format);
    Ok(DetectedFile {
        path: path.to_string_lossy().into_owned(),
        extension: ext,
        detected_format: format,
        mime,
        category,
        basis,
        confidence,
        size_bytes: size,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join("fw_detection_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::File::create(&p).unwrap().write_all(bytes).unwrap();
        p
    }

    #[test]
    fn png_signature_detected() {
        let p = tmp_file("a.png", &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0]);
        let d = detect_file(&p).unwrap();
        assert_eq!(d.detected_format, "png");
        assert_eq!(d.confidence, 1.0);
        assert_eq!(d.basis, "signature+extension");
    }

    #[test]
    fn extension_mismatch_prefers_signature() {
        // 扩展名是 .png 但内容是 PDF 签名
        let p = tmp_file("fake.png", b"%PDF-1.7 fake content");
        let d = detect_file(&p).unwrap();
        assert_eq!(d.detected_format, "pdf");
        assert_eq!(d.confidence, 0.85);
        assert_eq!(d.basis, "signature");
    }

    #[test]
    fn extension_fallback() {
        let p = tmp_file("note.md", b"# hello\n");
        let d = detect_file(&p).unwrap();
        assert_eq!(d.detected_format, "md");
        assert_eq!(d.basis, "extension");
        assert_eq!(d.confidence, 0.6);
    }

    #[test]
    fn ncm_signature_and_category() {
        // 魔数命中且扩展名一致
        let p = tmp_file("song.ncm", b"CTENFDAM\x02\x00rest-bytes-here");
        let d = detect_file(&p).unwrap();
        assert_eq!(d.detected_format, "ncm");
        assert_eq!(d.basis, "signature+extension");
        assert_eq!(d.category, Category::Audio);
        // 扩展名兜底（无魔数内容）
        let p2 = tmp_file("bare.ncm", b"no-signature-here");
        let d2 = detect_file(&p2).unwrap();
        assert_eq!(d2.detected_format, "ncm");
        assert_eq!(d2.category, Category::Audio);
        // 乱扩展名以签名为准
        let p3 = tmp_file("fake.mp3", b"CTENFDAM\x02\x00rest-bytes-here");
        let d3 = detect_file(&p3).unwrap();
        assert_eq!(d3.detected_format, "ncm");
        assert_eq!(d3.basis, "signature");
    }

    #[test]
    fn encrypted_music_extensions_and_signatures() {
        // 扩展名兜底：QQ / 酷狗 / 酷我
        for (name, expect) in [
            ("a.qmc0", "qmc0"),
            ("a.qmc3", "qmc3"),
            ("a.mflac", "mflac"),
            ("a.mgg", "mgg"),
            ("a.kgm", "kgm"),
            ("a.kgma", "kgma"),
            ("a.vpr", "vpr"),
            ("a.kwm", "kwm"),
        ] {
            let p = tmp_file(name, b"no-signature-here-pad-pad");
            let d = detect_file(&p).unwrap();
            assert_eq!(d.detected_format, expect, "{name}");
            assert_eq!(d.category, Category::Audio, "{name}");
        }
        // 酷狗魔数命中（乱扩展名以签名为准）
        let kgm_head: [u8; 16] = [
            0x7C, 0xD5, 0x32, 0xEB, 0x86, 0x02, 0x7F, 0x4B, 0xA8, 0xAF, 0xA6, 0x8E, 0x0F, 0xFF,
            0x99, 0x14,
        ];
        let p = tmp_file("fake.mp3", &kgm_head);
        let d = detect_file(&p).unwrap();
        assert_eq!(d.detected_format, "kgm");
        assert_eq!(d.basis, "signature");
        // QQ 尾标命中：尾部 QTag
        let csv = "QUJDREVGRw==,12345,2";
        let mut tail = csv.as_bytes().to_vec();
        tail.extend_from_slice(&(csv.len() as u32).to_be_bytes());
        tail.extend_from_slice(b"QTag");
        let mut body = vec![0x55u8; 3000];
        body.extend_from_slice(&tail);
        let p2 = tmp_file("song.bin", &body);
        let d2 = detect_file(&p2).unwrap();
        assert_eq!(d2.detected_format, "mflac");
        assert_eq!(d2.category, Category::Audio);
        assert_eq!(d2.basis, "signature");
    }

    #[test]
    fn unknown_no_extension() {
        let p = tmp_file("README", b"plain text without signature");
        let d = detect_file(&p).unwrap();
        assert_eq!(d.detected_format, "unknown");
        assert_eq!(d.confidence, 0.0);
    }
}
