//! 加密音乐解密适配器（QQ 音乐 QMC / 酷狗 KGM/KGMA/VPR / 酷我 KWM）。
//! 流密码与容器解析移植自 MIT 实现 HRuiCcc/music-geshizhuanhuan
//! （music_unlock/ciphers.py 与 formats/qmc|kgm|kwm.py），本包不做转码。
//! 达到 sniff 要求的内部格式后停下，换编码交给 FFmpeg 引擎，本包不依赖它。

mod ciphers;
mod kgm;
mod kwm;
mod qmc;

use fw_engine_manager::{EngineAdapter, EngineProbe};
use fw_error::{ensure_output_safe, AppError, AppResult, SupportState};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{self, Write};
use std::path::Path;

pub const ENGINE_NAME: &str = "music-decrypt";

const STREAM_CHUNK: usize = 64 * 1024;

/// 平台标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MusicPlatform {
    QqMusic,
    KuGou,
    KuWo,
}

impl MusicPlatform {
    pub fn label(self) -> &'static str {
        match self {
            MusicPlatform::QqMusic => "QQ音乐",
            MusicPlatform::KuGou => "酷狗音乐",
            MusicPlatform::KuWo => "酷我音乐",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            MusicPlatform::QqMusic => "qq",
            MusicPlatform::KuGou => "kugou",
            MusicPlatform::KuWo => "kuwo",
        }
    }
}

/// 加密音乐探测结果：平台、内部格式、元数据（QQ 无内嵌密钥时元数据为空）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MusicProbe {
    pub platform: MusicPlatform,
    /// 解密后嗅探出的内部格式：mp3|flac|m4a|wav|ogg|unknown
    pub inner_format: String,
    pub extension: String,
    pub format_confirmed: bool,
    pub title: String,
    pub artists: Vec<String>,
    pub album: String,
    /// 码率（bps），无元数据时 None
    pub bitrate: Option<u64>,
    /// 时长（毫秒），无元数据时 None
    pub duration_ms: Option<u64>,
    pub size_bytes: u64,
    pub has_cover: bool,
    /// 需要外部密钥/库时的人话说明（空 = 无需）
    pub note: String,
}

/// 按扩展名 + 文件头判定平台（签名优先由 file-detection 负责，这里只做引擎内部分派）。
pub fn platform_of(path: &Path) -> Option<MusicPlatform> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    platform_of_ext(&ext).or_else(|| {
        // 双扩展名 .kgm.flac / .vpr.flac
        let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
        if name.ends_with(".kgm.flac") || name.ends_with(".vpr.flac") {
            Some(MusicPlatform::KuGou)
        } else {
            None
        }
    })
}

pub fn platform_of_ext(ext: &str) -> Option<MusicPlatform> {
    match ext {
        "qmc0" | "qmc1" | "qmc2" | "qmc3" | "qmc4" | "qmc6" | "qmc8" | "qmcflac"
        | "qmcogg" | "mflac" | "mflac0" | "mgg" | "mgg0" | "mgg1" | "mggl" | "mmp4"
        | "tkm" | "bkcmp3" | "bkcm4a" | "bkcflac" | "bkcwav" | "bkcape" | "bkcogg"
        | "bkcwma" | "666c6163" | "6d7033" | "6f6767" | "6d3461" | "776176" => {
            Some(MusicPlatform::QqMusic)
        }
        "kgm" | "kgma" | "vpr" | "kgg" => Some(MusicPlatform::KuGou),
        "kwm" => Some(MusicPlatform::KuWo),
        _ => None,
    }
}

/// 内部真实格式嗅探（与 file-detection 同口径，这里只取头部）。
pub fn sniff_inner(head: &[u8]) -> Option<&'static str> {
    let h = head;
    let starts = |p: &[u8]| h.len() >= p.len() && &h[..p.len()] == p;
    if starts(b"fLaC") {
        Some("flac")
    } else if starts(b"OggS") {
        Some("ogg")
    } else if starts(b"ID3") {
        Some("mp3")
    } else if starts(b"RIFF") && h.len() > 11 && &h[8..12] == b"WAVE" {
        Some("wav")
    } else if h.len() >= 8 && &h[4..8] == b"ftyp" {
        Some("m4a")
    } else if h.len() >= 2 && h[0] == 0xFF && (h[1] & 0xE0) == 0xE0 {
        Some("mp3")
    } else {
        None
    }
}

fn unknown_probe(platform: MusicPlatform, size: u64, note: &str) -> MusicProbe {
    MusicProbe {
        platform,
        inner_format: "unknown".into(),
        extension: "bin".into(),
        format_confirmed: false,
        title: String::new(),
        artists: Vec::new(),
        album: String::new(),
        bitrate: None,
        duration_ms: None,
        size_bytes: size,
        has_cover: false,
        note: note.to_string(),
    }
}

/// 探测加密音乐头：内部格式 + 平台元数据。QQ 无内嵌密钥或酷狗 KGG 时不报错，在 note 里说明。
pub fn probe_music_decrypt(path: &Path) -> AppResult<MusicProbe> {
    if !path.exists() {
        return Err(AppError::FileNotFound(path.to_path_buf()));
    }
    let size = std::fs::metadata(path)?.len();
    let platform = platform_of(path)
        .ok_or_else(|| AppError::UnsupportedFormat("不是受支持的加密音乐文件".into()))?;
    match platform {
        MusicPlatform::QqMusic => qmc::probe(path, size),
        MusicPlatform::KuGou => kgm::probe(path, size),
        MusicPlatform::KuWo => kwm::probe(path, size),
    }
}

/// 进度/取消拦截 writer：decode 逻辑在平台模块里按块调用，取消时返回 io 错误中断。
struct ProgressWriter<F: FnMut(f64)> {
    inner: std::io::BufWriter<std::fs::File>,
    written: u64,
    total: u64,
    progress: F,
}

impl<F: FnMut(f64)> ProgressWriter<F> {
    fn new(file: std::fs::File, total: u64, progress: F) -> Self {
        Self { inner: std::io::BufWriter::new(file), written: 0, total, progress }
    }
    fn report(&mut self) {
        let p = if self.total == 0 {
            1.0
        } else {
            (self.written as f64 / self.total as f64).min(0.99)
        };
        (self.progress)(p);
    }
}

impl<F: FnMut(f64)> Write for ProgressWriter<F> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.written = self.written.saturating_add(n as u64);
        self.report();
        Ok(n)
    }
    fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
        self.inner.write_all(buf)?;
        self.written = self.written.saturating_add(buf.len() as u64);
        self.report();
        Ok(())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// 单文件解密到 writer（平台模块共用）：按块解密、回调进度、响应取消。
fn decode_stream_to_writer<R: std::io::Read + ?Sized>(
    reader: &mut R,
    out: &mut ProgressWriter<impl FnMut(f64)>,
    mut decrypt_chunk: impl FnMut(&mut [u8], u64),
    cancelled: &dyn Fn() -> bool,
) -> AppResult<u64> {
    let mut buf = vec![0u8; STREAM_CHUNK];
    let mut offset: u64 = 0;
    loop {
        if cancelled() {
            return Err(AppError::Cancelled);
        }
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        decrypt_chunk(&mut buf[..n], offset);
        out.write_all(&buf[..n])?;
        offset += n as u64;
    }
    out.flush()?;
    Ok(offset)
}

fn cleanup_partial(output: &Path, e: AppError) -> AppError {
    let _ = std::fs::remove_file(output);
    e
}

pub struct MusicDecryptEngine;

impl MusicDecryptEngine {
    pub fn new() -> Self {
        Self
    }
}

impl Default for MusicDecryptEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl EngineAdapter for MusicDecryptEngine {
    fn name(&self) -> &str {
        ENGINE_NAME
    }

    fn version(&self) -> String {
        // 移植源版本锚点（music-geshizhuanhuan main，算法逐字节移植）
        "mit-port (music-geshizhuanhuan)".to_string()
    }

    fn probe(&self) -> EngineProbe {
        let mut caps = HashMap::new();
        caps.insert("qq_qmc_v1".into(), true);
        caps.insert("qq_qmc_v2_ekey".into(), true);
        caps.insert("kugou_kgm_v1_v4".into(), true);
        caps.insert("kuwo_kwm".into(), true);
        EngineProbe {
            engine: ENGINE_NAME.into(),
            version: Some(self.version()),
            available: true,
            capabilities: caps,
            state: SupportState::Tested,
            note: "纯 Rust 流式解密；QQ musicex 无密钥与酷狗 KGG(v5) 明确报错不假转".into(),
        }
    }

    fn validate_input(&self, path: &Path) -> AppResult<()> {
        if !path.exists() {
            return Err(AppError::FileNotFound(path.to_path_buf()));
        }
        if platform_of(path).is_none() {
            return Err(AppError::UnsupportedFormat(
                "不是受支持的加密音乐文件（QQ / 酷狗 / 酷我）".into(),
            ));
        }
        Ok(())
    }

    fn validate_params(&self, params: &serde_json::Value) -> AppResult<()> {
        if !params.is_object() {
            return Err(AppError::InvalidParameter("参数必须是 JSON 对象".into()));
        }
        Ok(())
    }

    fn execute(
        &self,
        input: &Path,
        output: &Path,
        params: &serde_json::Value,
        progress: &mut dyn FnMut(f64),
        cancelled: &dyn Fn() -> bool,
    ) -> AppResult<()> {
        self.validate_input(input)?;
        self.validate_params(params)?;
        let allow_ow = params
            .get("allow_overwrite")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        ensure_output_safe(&[input.to_path_buf()], output, allow_ow)?;
        if cancelled() {
            return Err(AppError::Cancelled);
        }
        if let Some(parent) = output.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let platform = platform_of(input).unwrap();
        let file = std::fs::File::create(output)?;
        let total = std::fs::metadata(input)?.len();
        let mut writer = ProgressWriter::new(file, total, |_p: f64| {});

        let result = match platform {
            MusicPlatform::QqMusic => qmc::execute(input, &mut writer, cancelled),
            MusicPlatform::KuGou => kgm::execute(input, &mut writer, cancelled),
            MusicPlatform::KuWo => kwm::execute(input, &mut writer, cancelled),
        };
        if let Err(e) = result {
            return Err(cleanup_partial(output, e));
        }
        if cancelled() {
            return Err(cleanup_partial(output, AppError::Cancelled));
        }
        self.validate_output(output)?;
        progress(1.0);
        Ok(())
    }

    fn validate_output(&self, path: &Path) -> AppResult<()> {
        if !path.exists() {
            return Err(AppError::Engine {
                engine: ENGINE_NAME.into(),
                message: format!("输出不存在：{}", path.display()),
            });
        }
        let mut head = [0u8; 64];
        let mut f = std::fs::File::open(path)?;
        use std::io::Read as _;
        let n = f.read(&mut head)?;
        let sniffed = sniff_inner(&head[..n]);
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match sniffed {
            Some(fmt) if fmt == ext.as_str() => Ok(()),
            Some(fmt) => Err(AppError::Engine {
                engine: ENGINE_NAME.into(),
                message: format!("输出音频头不可识别或与扩展名 .{ext} 不符（嗅探为 {fmt}），拒绝交付"),
            }),
            None => Err(AppError::Engine {
                engine: ENGINE_NAME.into(),
                message: format!("输出音频头不可识别（.{}），拒绝交付", ext),
            }),
        }
    }
}
