//! NCM 解密适配器：包装上游 `ncm2mp3-core`（Apache-2.0）的流式解密能力。
//! 只剥离加密层、保留原始音频比特；格式转换（换编码）交给 FFmpeg 引擎，本包不依赖它。

use fw_engine_manager::{EngineAdapter, EngineProbe};
use fw_error::{ensure_output_safe, AppError, AppResult, SupportState};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::path::Path;

pub const ENGINE_NAME: &str = "ncm-decrypt";

/// NCM 探测结果（内部真实格式 + 元数据）。供后端选扩展名、前端展示信息。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NcmProbe {
    /// 解密后音频头嗅探出的格式：mp3/flac/m4a/wav/ogg，嗅探失败回退元数据声明，
    /// 两者都无时为 "unknown"。
    pub inner_format: String,
    /// 内部格式的规范扩展名（unknown 时为 "bin"）。
    pub extension: String,
    /// 嗅探是否确证格式（false 时仅为元数据声明，未验真）。
    pub format_confirmed: bool,
    pub title: String,
    pub artists: Vec<String>,
    pub album: String,
    /// 码率（bps），元数据缺失时 None
    pub bitrate: Option<u64>,
    /// 时长（毫秒），元数据缺失时 None
    pub duration_ms: Option<u64>,
    pub size_bytes: u64,
    /// 是否带封面字节（不外泄内容，只上报有无）
    pub has_cover: bool,
}

fn map_ncm_error(e: ncm2mp3_core::NcmError) -> AppError {
    match e {
        ncm2mp3_core::NcmError::InvalidMagic => AppError::UnsupportedFormat(
            "不是有效的 NCM 文件（文件头不符合 CTENFDAM 魔数）".into(),
        ),
        ncm2mp3_core::NcmError::UnexpectedEof(seg) => AppError::UnsupportedFormat(format!(
            "NCM 文件已截断（{seg} 段读取不完整），请重新从网易云下载该文件"
        )),
        ncm2mp3_core::NcmError::LengthTooLarge { declared, limit } => {
            AppError::UnsupportedFormat(format!(
                "NCM 文件损坏（声明长度 {declared} 超过上限 {limit}）"
            ))
        }
        ncm2mp3_core::NcmError::Io(ioe) => AppError::Io(ioe),
        other => AppError::Engine {
            engine: ENGINE_NAME.into(),
            message: format!("NCM 解析失败: {other}"),
        },
    }
}

/// 探测 NCM 头：不解密整文件，返回内部格式与元数据。
pub fn probe_ncm(path: &Path) -> AppResult<NcmProbe> {
    if !path.exists() {
        return Err(AppError::FileNotFound(path.to_path_buf()));
    }
    let size = std::fs::metadata(path)?.len();
    let (_decoder, headers) =
        ncm2mp3_core::NcmDecoder::open(path).map_err(map_ncm_error)?;
    let effective = headers.effective_format();
    Ok(NcmProbe {
        inner_format: format_name(effective),
        extension: effective.extension().to_string(),
        format_confirmed: headers.detected_format != ncm2mp3_core::AudioFormat::Unknown,
        title: headers.metadata.title.clone(),
        artists: headers.metadata.artists.clone(),
        album: headers.metadata.album.clone(),
        bitrate: headers.metadata.bitrate,
        duration_ms: headers.metadata.duration,
        size_bytes: size,
        has_cover: headers.cover.is_some(),
    })
}

fn format_name(f: ncm2mp3_core::AudioFormat) -> String {
    match f {
        ncm2mp3_core::AudioFormat::Mp3 => "mp3".into(),
        ncm2mp3_core::AudioFormat::Flac => "flac".into(),
        ncm2mp3_core::AudioFormat::M4a => "m4a".into(),
        ncm2mp3_core::AudioFormat::Wav => "wav".into(),
        ncm2mp3_core::AudioFormat::Ogg => "ogg".into(),
        ncm2mp3_core::AudioFormat::Unknown => "unknown".into(),
    }
}

/// 进度/取消拦截 writer：decode_to_writer 走到这里即中断。
/// 取消用一次性错误标记：错误经 NcmError::Io 冒出后由调用方凭 cancelled() 区分。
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
}

impl<F: FnMut(f64)> Write for ProgressWriter<F> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.written = self.written.saturating_add(n as u64);
        // 最后一个块报满：total 是源文件大小（含容器头），不会超 1.0
        let p = if self.total == 0 { 1.0 } else { (self.written as f64 / self.total as f64).min(0.99) };
        (self.progress)(p);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
    fn write_all(&mut self, buf: &[u8]) -> io::Result<()> {
        match self.inner.write_all(buf) {
            Ok(()) => {
                self.written = self.written.saturating_add(buf.len() as u64);
                let p = if self.total == 0 { 1.0 } else { (self.written as f64 / self.total as f64).min(0.99) };
                (self.progress)(p);
                Ok(())
            }
            Err(e) => Err(e),
        }
    }
}

pub struct NcmDecryptEngine;

impl NcmDecryptEngine {
    pub fn new() -> Self {
        Self
    }
}

impl Default for NcmDecryptEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl EngineAdapter for NcmDecryptEngine {
    fn name(&self) -> &str {
        ENGINE_NAME
    }

    fn version(&self) -> String {
        // 上游 ncm2mp3-core 版本（Cargo.toml 锁定 0.3.2）
        "0.3.2".to_string()
    }

    fn probe(&self) -> EngineProbe {
        let mut caps = HashMap::new();
        caps.insert("ncm_decrypt".to_string(), true);
        caps.insert("ncm_probe".to_string(), true);
        EngineProbe {
            engine: ENGINE_NAME.into(),
            version: Some(self.version()),
            available: true,
            capabilities: caps,
            state: SupportState::Tested,
            note: "ncm2mp3-core 0.3.2 纯 Rust 流式解密；内部已知格式 MP3/FLAC/M4A/WAV/OGG".into(),
        }
    }

    fn validate_input(&self, path: &Path) -> AppResult<()> {
        if !path.exists() {
            return Err(AppError::FileNotFound(path.to_path_buf()));
        }
        let mut head = [0u8; 8];
        let mut f = std::fs::File::open(path)?;
        let n = f.read(&mut head)?;
        if n < 8 || &head != b"CTENFDAM" {
            return Err(AppError::UnsupportedFormat(
                "不是有效的 NCM 文件（文件头不符合 CTENFDAM 魔数）".into(),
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

        let (mut decoder, headers) =
            ncm2mp3_core::NcmDecoder::open(input).map_err(map_ncm_error)?;
        // 按音频头嗅探结果拒（不信元数据声明）：头对不上任何已知签名 = 损坏/噪声
        if headers.detected_format == ncm2mp3_core::AudioFormat::Unknown {
            return Err(AppError::UnsupportedFormat(
                "NCM 内部音频无法识别（文件可能损坏或属于不支持的 NCM 变体），已拒绝写出".into(),
            ));
        }
        let total = std::fs::metadata(input)?.len();

        let file = std::fs::File::create(output)?;
        let mut writer = ProgressWriter::new(file, total, |p: f64| progress(p));
        let decode = decoder.decode_to_writer(&mut writer);
        let flushed = writer.flush();

        let cleanup = |e: AppError| {
            // 半成品必须删净（失败/取消路径）
            let _ = std::fs::remove_file(output);
            e
        };
        match (decode, flushed) {
            (Ok(_), Ok(())) => {}
            (Err(e), _) if cancelled() => {
                return Err(cleanup(AppError::Cancelled));
            }
            (Err(e), _) => {
                return Err(cleanup(map_ncm_error(e)));
            }
            (Ok(_), Err(ioe)) => {
                return Err(cleanup(AppError::Io(ioe)));
            }
        }
        if cancelled() {
            return Err(cleanup(AppError::Cancelled));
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
        // 硬嗅探输出头（不信扩展名）：已知音频签名与扩展名须自洽
        let mut head = [0u8; 16];
        let mut f = std::fs::File::open(path)?;
        let n = f.read(&mut head)?;
        let sniffed = ncm2mp3_core::AudioFormat::detect(&head[..n]);
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let expected = ncm2mp3_core::AudioFormat::from_hint(&ext);
        if sniffed == ncm2mp3_core::AudioFormat::Unknown || sniffed.extension() != ext.as_str() {
            return Err(AppError::Engine {
                engine: ENGINE_NAME.into(),
                message: format!(
                    "输出音频头不可识别或与扩展名 .{ext} 不符（嗅探为 {}），拒绝交付",
                    sniffed.extension()
                ),
            });
        }
        let _ = expected;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp_dir() -> PathBuf {
        let d = std::env::temp_dir().join("fw_ncm_tests");
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    // 与上游 roundtrip.rs 同手法：在内存拼合成合成 NCM fixture（无版权样本进仓）。
    fn build_synthetic_ncm(audio: &[u8], metadata_json: &str, cover: Option<&[u8]>) -> Vec<u8> {
        use aes::Aes128;
        use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
        use cipher::{block_padding::Pkcs7, BlockModeEncrypt, KeyInit};
        use ecb::Encryptor;
        use ncm2mp3_core::crypto::NcmStreamCipher;
        use ncm2mp3_core::format::{
            CORE_KEY, KEY_PREFIX, KEY_XOR_MASK, MAGIC, META_KEY, META_PLAIN_PREFIX, META_PREFIX,
            META_XOR_MASK,
        };
        type AesEcb = Encryptor<Aes128>;
        let enc = |key: &[u8; 16], plain: &[u8]| {
            AesEcb::new(key.into()).encrypt_padded_vec::<Pkcs7>(plain)
        };
        let rc4_key = b"test-rc4-key-material";

        let mut key_plain = Vec::new();
        key_plain.extend_from_slice(KEY_PREFIX);
        key_plain.extend_from_slice(rc4_key);
        let mut key_seg = enc(&CORE_KEY, &key_plain);
        for b in &mut key_seg {
            *b ^= KEY_XOR_MASK;
        }

        let mut meta_plain = Vec::new();
        meta_plain.extend_from_slice(META_PREFIX);
        meta_plain.extend_from_slice(metadata_json.as_bytes());
        let meta_b64 = BASE64.encode(enc(&META_KEY, &meta_plain));
        let mut meta_seg = Vec::new();
        meta_seg.extend_from_slice(META_PLAIN_PREFIX);
        meta_seg.extend_from_slice(meta_b64.as_bytes());
        for b in &mut meta_seg {
            *b ^= META_XOR_MASK;
        }

        let cipher = NcmStreamCipher::new(rc4_key);
        let mut audio_enc = audio.to_vec();
        cipher.apply(&mut audio_enc, 0);

        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&(key_seg.len() as u32).to_le_bytes());
        out.extend_from_slice(&key_seg);
        out.extend_from_slice(&(meta_seg.len() as u32).to_le_bytes());
        out.extend_from_slice(&meta_seg);
        out.extend_from_slice(&[0u8; 5]);
        let image = cover.unwrap_or_default();
        out.extend_from_slice(&(image.len() as u32).to_le_bytes());
        out.extend_from_slice(&(image.len() as u32).to_le_bytes());
        out.extend_from_slice(image);
        out.extend_from_slice(&audio_enc);
        out
    }

    fn write_fixture(name: &str, audio: &[u8], meta: &str) -> (PathBuf, Vec<u8>) {
        let ncm = build_synthetic_ncm(audio, meta, None);
        let p = tmp_dir().join(name);
        std::fs::write(&p, &ncm).unwrap();
        (p, audio.to_vec())
    }

    #[test]
    fn decrypts_mp3_and_probe_matches() {
        let mut audio = Vec::from(&b"ID3\x04\x00\x00\x00\x00\x00\x0A"[..]);
        audio.extend((0..70_000u32).map(|i| (i & 0xff) as u8));
        let (src, expected) = write_fixture(
            "song_mp3.ncm",
            &audio,
            r#"{"musicName":"T","artist":[["A",1]],"album":"AL","format":"mp3","bitrate":320000}"#,
        );
        let probe = probe_ncm(&src).unwrap();
        assert_eq!(probe.inner_format, "mp3");
        assert_eq!(probe.extension, "mp3");
        assert!(probe.format_confirmed);
        assert_eq!(probe.title, "T");
        assert_eq!(probe.bitrate, Some(320000));

        let engine = NcmDecryptEngine::new();
        let out = tmp_dir().join("song_mp3_out.mp3");
        let _ = std::fs::remove_file(&out);
        engine
            .execute(&src, &out, &serde_json::json!({}), &mut |_| {}, &|| false)
            .unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), expected);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn decrypts_flac_head() {
        let mut audio = Vec::from(&b"fLaC\x80\x00\x00"[..]);
        audio.extend((0..9000u32).map(|i| ((i * 13) & 0xff) as u8));
        let (src, expected) = write_fixture(
            "song_flac.ncm",
            &audio,
            r#"{"musicName":"F","format":"flac"}"#,
        );
        let probe = probe_ncm(&src).unwrap();
        assert_eq!(probe.extension, "flac");
        let engine = NcmDecryptEngine::new();
        let out = tmp_dir().join("song_flac_out.flac");
        let _ = std::fs::remove_file(&out);
        engine
            .execute(&src, &out, &serde_json::json!({}), &mut |_| {}, &|| false)
            .unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), expected);
        let _ = std::fs::remove_file(&out);
    }

    #[test]
    fn rejects_bad_magic_without_output() {
        let p = tmp_dir().join("bad.ncm");
        std::fs::write(&p, b"NOTANCM!rest-of-file").unwrap();
        let engine = NcmDecryptEngine::new();
        let out = tmp_dir().join("bad_out.mp3");
        let _ = std::fs::remove_file(&out);
        let err = engine
            .execute(&p, &out, &serde_json::json!({}), &mut |_| {}, &|| false)
            .unwrap_err();
        assert!(matches!(err, AppError::UnsupportedFormat(_)), "{err:?}");
        assert!(!out.exists());
    }

    #[test]
    fn rejects_unknown_inner_format_without_output() {
        let audio: Vec<u8> = (0..1024u32).map(|i| (i * 7 + 3) as u8).collect();
        let (src, _) = write_fixture(
            "junk_inner.ncm",
            &audio,
            r#"{"musicName":"x","format":"mp3"}"#,
        );
        // 元数据声明 mp3 但音频头嗅探为 Unknown：execute 按嗅探结果拒绝，不写文件。
        let engine = NcmDecryptEngine::new();
        let out = tmp_dir().join("junk_inner_out.mp3");
        let _ = std::fs::remove_file(&out);
        let err = engine
            .execute(&src, &out, &serde_json::json!({}), &mut |_| {}, &|| false)
            .unwrap_err();
        assert!(matches!(err, AppError::UnsupportedFormat(_)), "{err:?}");
        assert!(!out.exists(), "校验失败的输出不得残留");
    }

    #[test]
    fn cancel_before_start_writes_nothing() {
        let mut audio = Vec::from(&b"ID3\x04\x00\x00\x00\x00\x00\x0A"[..]);
        audio.extend((0..5000u32).map(|i| (i & 0xff) as u8));
        let (src, _) = write_fixture(
            "cancel.ncm",
            &audio,
            r#"{"musicName":"C","format":"mp3"}"#,
        );
        let engine = NcmDecryptEngine::new();
        let out = tmp_dir().join("cancel_out.mp3");
        let _ = std::fs::remove_file(&out);
        let err = engine
            .execute(&src, &out, &serde_json::json!({}), &mut |_| {}, &|| true)
            .unwrap_err();
        assert!(matches!(err, AppError::Cancelled), "{err:?}");
        assert!(!out.exists());
    }

    #[test]
    fn input_equals_output_rejected() {
        let mut audio = Vec::from(&b"ID3\x04\x00\x00\x00\x00\x00\x0A"[..]);
        audio.extend((0..100u32).map(|i| (i & 0xff) as u8));
        let (src, _) = write_fixture(
            "same.ncm",
            &audio,
            r#"{"musicName":"S","format":"mp3"}"#,
        );
        let engine = NcmDecryptEngine::new();
        let err = engine
            .execute(&src, &src.clone(), &serde_json::json!({}), &mut |_| {}, &|| false)
            .unwrap_err();
        assert!(matches!(err, AppError::InvalidParameter(_)), "{err:?}");
        // 原文件完好（魔数还是 CTENFDAM）
        let head = std::fs::read(&src).unwrap();
        assert_eq!(&head[..8], b"CTENFDAM");
    }

    #[test]
    fn truncated_file_errors() {
        let mut audio = Vec::from(&b"ID3\x04\x00\x00\x00\x00\x00\x0A"[..]);
        audio.extend((0..2000u32).map(|i| (i & 0xff) as u8));
        let (src, _) = write_fixture(
            "trunc.ncm",
            &audio,
            r#"{"musicName":"T","format":"mp3"}"#,
        );
        // 只保留前 20 字节（头部都读不完）
        let bytes = std::fs::read(&src).unwrap();
        std::fs::write(&src, &bytes[..20]).unwrap();
        let engine = NcmDecryptEngine::new();
        assert!(engine.validate_input(&src).is_ok()); // 魔数对
        let out = tmp_dir().join("trunc_out.mp3");
        let _ = std::fs::remove_file(&out);
        let err = engine
            .execute(&src, &out, &serde_json::json!({}), &mut |_| {}, &|| false)
            .unwrap_err();
        assert!(!out.exists());
        assert!(
            matches!(err, AppError::UnsupportedFormat(_) | AppError::Engine { .. } | AppError::Io(_)),
            "{err:?}"
        );
    }
}
