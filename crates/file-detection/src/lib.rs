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
        "mp3" | "ncm" | "wav" | "flac" | "ogg" | "opus" | "m4a" | "aac" | "aiff" => Category::Audio,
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
    let sig = sniff_signature(path);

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
    fn unknown_no_extension() {
        let p = tmp_file("README", b"plain text without signature");
        let d = detect_file(&p).unwrap();
        assert_eq!(d.detected_format, "unknown");
        assert_eq!(d.confidence, 0.0);
    }
}
