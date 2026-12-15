//! FFmpeg Adapter（音视频）：子进程调用 BtbN LGPL 构建。
//! 许可证：LGPL-2.1+（无 libx264/libx265/fdk-aac），登记见 engines/manifests/ffmpeg.toml。
//! 引擎定位顺序：FW_FFMPEG_DIR 环境变量 > 项目 engines/windows/extracted/*/bin > 报错（不联网下载、不走系统 PATH 冒充）。

use fw_engine_manager::{EngineAdapter, EngineProbe};
use fw_error::{ensure_output_safe, AppError, AppResult, SupportState};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

static VERSION_CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, String>>> =
    std::sync::OnceLock::new();

fn version_cache() -> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
    VERSION_CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// 引擎子进程构造：Windows 下附 CREATE_NO_WINDOW，避免 GUI 父进程拉起控制台程序时闪黑框。
fn engine_command(exe: impl AsRef<Path>) -> Command {
    let mut cmd = Command::new(exe.as_ref());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

pub struct FfmpegEngine {
    bin_dir: Option<PathBuf>,
}

impl FfmpegEngine {
    pub fn new() -> Self {
        Self {
            bin_dir: locate_bin_dir(),
        }
    }

    pub fn with_bin_dir(dir: PathBuf) -> Self {
        Self {
            bin_dir: Some(dir),
        }
    }

    pub fn ffmpeg(&self) -> Option<PathBuf> {
        self.bin_dir.as_ref().map(|d| d.join("ffmpeg.exe"))
    }
    pub fn ffprobe(&self) -> Option<PathBuf> {
        self.bin_dir.as_ref().map(|d| d.join("ffprobe.exe"))
    }

    fn require_ffmpeg(&self) -> AppResult<PathBuf> {
        let exe = self
            .ffmpeg()
            .ok_or_else(|| AppError::EngineMissing("ffmpeg 二进制未随包提供（engines/windows 缺失）".into()))?;
        if !exe.exists() {
            return Err(AppError::EngineMissing(format!(
                "ffmpeg.exe 不存在：{}",
                exe.display()
            )));
        }
        Ok(exe)
    }

    /// 探测版本（真实跑 -version 第一行）。进程内缓存：同一 exe 只跑一次，
    /// 避免首页每次刷新都起子进程扫 90MB 的 avcodec（杀软扫描慢就是卡顿主因）。
    pub fn probe_version(&self) -> Option<String> {
        let exe = self.ffmpeg()?;
        let key = exe.to_string_lossy().into_owned();
        if let Some(v) = version_cache().lock().unwrap().get(&key) {
            return Some(v.clone());
        }
        let out = engine_command(&exe).arg("-version").output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        let v = text
            .lines()
            .next()
            .map(|l| l.trim().to_string())
            .filter(|s| !s.is_empty())?;
        version_cache().lock().unwrap().insert(key, v.clone());
        Some(v)
    }
}

impl Default for FfmpegEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn locate_bin_dir() -> Option<PathBuf> {
    // 外壳首启解压后会设置 FW_FFMPEG_DIR 指向数据目录/ffmpeg-bin（最高优先级）
    if let Ok(dir) = std::env::var("FW_FFMPEG_DIR") {
        let p = PathBuf::from(dir);
        if p.join("ffmpeg.exe").exists() {
            return Some(p);
        }
    }
    // 开发期：从当前 exe / cwd 上溯找 engines/windows/extracted/*/bin
    let mut starts: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        starts.push(exe);
    }
    starts.push(std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    for start in starts {
        let mut dir = Some(start.as_path());
        for _ in 0..6 {
            let Some(d) = dir else { break };
            let cand = d.join("engines/windows/extracted");
            if cand.is_dir()
                && let Ok(entries) = std::fs::read_dir(&cand) {
                    for e in entries.flatten() {
                        let b = e.path().join("bin");
                        if b.join("ffmpeg.exe").exists() {
                            return Some(b);
                        }
                    }
                }
            dir = d.parent();
        }
    }
    None
}

/// ffprobe 拿时长（秒），失败返回 None。
pub fn probe_duration(ffprobe: &Path, input: &Path) -> Option<f64> {
    let out = engine_command(ffprobe)
        .args([
            "-v", "error", "-show_entries", "format=duration",
            "-of", "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(input)
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().ok()
}

fn audio_args(params: &serde_json::Value, out_ext: &str) -> Vec<String> {
    let mut a: Vec<String> = Vec::new();
    match out_ext {
        "mp3" => {
            a.push("-codec:a".into());
            a.push("libmp3lame".into());
            if let Some(br) = params.get("bitrate_kbps").and_then(|v| v.as_u64()) {
                a.push("-b:a".into());
                a.push(format!("{br}k"));
            }
        }
        "aac" | "m4a" => {
            a.push("-codec:a".into());
            a.push("aac".into());
        }
        "ogg" => {
            a.push("-codec:a".into());
            a.push("libvorbis".into());
        }
        "opus" => {
            a.push("-codec:a".into());
            a.push("libopus".into());
        }
        "wav" => {
            a.push("-codec:a".into());
            a.push("pcm_s16le".into());
        }
        "flac" => {
            a.push("-codec:a".into());
            a.push("flac".into());
        }
        _ => {}
    }
    if let Some(sr) = params.get("sample_rate").and_then(|v| v.as_u64()) {
        a.push("-ar".into());
        a.push(sr.to_string());
    }
    if let Some(ch) = params.get("channels").and_then(|v| v.as_u64()) {
        a.push("-ac".into());
        a.push(ch.to_string());
    }
    a
}

fn video_args(params: &serde_json::Value) -> Vec<String> {
    let mut a: Vec<String> = Vec::new();
    // LGPL 构建无 libx264：默认 libopenh264（并标注其弱于 x264）
    let codec = params
        .get("video_codec")
        .and_then(|v| v.as_str())
        .unwrap_or("libopenh264");
    a.push("-c:v".into());
    a.push(codec.to_string());
    a.push("-pix_fmt".into());
    a.push("yuv420p".into());
    if let Some(w) = params.get("width").and_then(|v| v.as_u64())
        && let Some(h) = params.get("height").and_then(|v| v.as_u64()) {
            a.push("-vf".into());
            a.push(format!("scale={w}:{h}"));
        }
    if let Some(crf) = params.get("crf").and_then(|v| v.as_u64()) {
        a.push("-crf".into());
        a.push(crf.to_string());
    }
    // 音频默认拷贝（无音轨时 ffmpeg 自动跳过）
    a.push("-c:a".into());
    a.push("aac".into());
    a
}

impl EngineAdapter for FfmpegEngine {
    fn name(&self) -> &str {
        "ffmpeg"
    }

    fn version(&self) -> String {
        self.probe_version()
            .unwrap_or_else(|| "unknown (engine missing)".to_string())
    }

    fn probe(&self) -> EngineProbe {
        let available = self.ffmpeg().map(|p| p.exists()).unwrap_or(false);
        let mut caps = HashMap::new();
        for c in ["audio_convert", "video_convert", "audio_extract", "media_info"] {
            caps.insert(c.to_string(), available);
        }
        EngineProbe {
            engine: self.name().to_string(),
            version: self.probe_version(),
            available,
            capabilities: caps,
            state: if available {
                SupportState::Tested
            } else {
                SupportState::EngineMissing
            },
            note: if available {
                "BtbN LGPL 构建（无 libx264/libx265/fdk-aac），H.264 走 libopenh264".into()
            } else {
                "FFmpeg 二进制未随包提供 — 请重新获取完整包（不联网下载引擎）".into()
            },
        }
    }

    fn validate_input(&self, path: &Path) -> AppResult<()> {
        if !path.exists() {
            return Err(AppError::FileNotFound(path.to_path_buf()));
        }
        let probe = self
            .ffprobe()
            .ok_or_else(|| AppError::EngineMissing("ffprobe 缺失".into()))?;
        let out = engine_command(&probe)
            .args(["-v", "error", "-show_entries", "format=format_name"])
            .arg(path)
            .output()
            .map_err(|e| AppError::Engine { engine: "ffmpeg".into(), message: format!("ffprobe 启动失败: {e}") })?;
        if !out.status.success() || out.stdout.is_empty() {
            return Err(AppError::Engine {
                engine: "ffmpeg".into(),
                message: format!("无法识别输入媒体：{}", path.display()),
            });
        }
        Ok(())
    }

    fn validate_params(&self, params: &serde_json::Value) -> AppResult<()> {
        if !params.is_object() {
            return Err(AppError::InvalidParameter("参数必须是 JSON 对象".into()));
        }
        if let Some(c) = params.get("video_codec").and_then(|v| v.as_str())
            && (c.eq_ignore_ascii_case("libx264") || c.eq_ignore_ascii_case("libx265")) {
                return Err(AppError::InvalidParameter(format!(
                    "LGPL 构建不含 {c}（GPL 编码器），请改用 libopenh264"
                )));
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
        let ffmpeg = self.require_ffmpeg()?;
        self.validate_input(input)?;
        self.validate_params(params)?;
        let allow_ow = params.get("allow_overwrite").and_then(|v| v.as_bool()).unwrap_or(false);
        ensure_output_safe(&[input.to_path_buf()], output, allow_ow)?;
        if cancelled() {
            return Err(AppError::Cancelled);
        }
        if let Some(parent) = output.parent()
            && !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        let out_ext = output
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        let mut args: Vec<String> = vec!["-y".into(), "-i".into(), input.to_string_lossy().into_owned()];
        let is_video_out = matches!(out_ext.as_str(), "mp4" | "mkv" | "mov" | "webm" | "avi");
        let extract_audio = params.get("extract_audio").and_then(|v| v.as_bool()).unwrap_or(false);
        if extract_audio {
            args.push("-vn".into());
            args.extend(audio_args(params, &out_ext));
        } else if is_video_out {
            args.extend(video_args(params));
        } else {
            // 音频输出
            args.extend(audio_args(params, &out_ext));
        }
        args.push(output.to_string_lossy().into_owned());

        let duration = self
            .ffprobe()
            .and_then(|p| probe_duration(&p, input))
            .unwrap_or(0.0);

        let mut child = engine_command(&ffmpeg)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| AppError::Engine { engine: "ffmpeg".into(), message: format!("ffmpeg 启动失败: {e}") })?;

        let stderr = child.stderr.take().expect("stderr piped");
        let reader = BufReader::new(stderr);
        let mut last_err = String::new();
        for line in reader.lines() {
            let line = line.map_err(AppError::Io)?;
            if cancelled() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(AppError::Cancelled);
            }
            // 解析 time=HH:MM:SS.xx 算进度
            if duration > 0.0
                && let Some(idx) = line.find("time=") {
                    let rest = &line[idx + 5..];
                    let tok: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
                    let parts: Vec<&str> = tok.split(':').collect();
                    if parts.len() == 3
                        && let (Ok(h), Ok(m), Ok(s)) = (
                            parts[0].parse::<f64>(),
                            parts[1].parse::<f64>(),
                            parts[2].parse::<f64>(),
                        ) {
                            let cur = h * 3600.0 + m * 60.0 + s;
                            progress((cur / duration).clamp(0.0, 0.99));
                        }
                }
            if line.contains("Error") || line.contains("error") {
                last_err = line;
            }
        }

        let status = child.wait().map_err(AppError::Io)?;
        if cancelled() {
            return Err(AppError::Cancelled);
        }
        if !status.success() {
            return Err(AppError::Engine {
                engine: "ffmpeg".into(),
                message: format!("转码失败 (exit {:?}) {}", status.code(), last_err),
            });
        }
        self.validate_output(output)?;
        progress(1.0);
        Ok(())
    }

    fn validate_output(&self, path: &Path) -> AppResult<()> {
        if !path.exists() {
            return Err(AppError::Engine {
                engine: "ffmpeg".into(),
                message: format!("输出不存在：{}", path.display()),
            });
        }
        let probe = self
            .ffprobe()
            .ok_or_else(|| AppError::EngineMissing("ffprobe 缺失".into()))?;
        let out = engine_command(&probe)
            .args(["-v", "error", "-show_entries", "format=format_name"])
            .arg(path)
            .output()
            .map_err(|e| AppError::Engine { engine: "ffmpeg".into(), message: format!("ffprobe 失败: {e}") })?;
        if !out.status.success() || out.stdout.is_empty() {
            return Err(AppError::Engine {
                engine: "ffmpeg".into(),
                message: "输出不可被 ffprobe 识别".into(),
            });
        }
        Ok(())
    }
}

/// 媒体信息（ffprobe JSON 的精简版）。
pub fn media_info(engine: &FfmpegEngine, path: &Path) -> AppResult<serde_json::Value> {
    let probe = engine
        .ffprobe()
        .ok_or_else(|| AppError::EngineMissing("ffprobe 缺失".into()))?;
    let out = engine_command(&probe)
        .args([
            "-v", "error", "-show_format", "-show_streams",
            "-of", "json",
        ])
        .arg(path)
        .output()
        .map_err(|e| AppError::Engine { engine: "ffmpeg".into(), message: e.to_string() })?;
    if !out.status.success() {
        return Err(AppError::Engine {
            engine: "ffmpeg".into(),
            message: "ffprobe 解析失败".into(),
        });
    }
    serde_json::from_slice(&out.stdout)
        .map_err(|e| AppError::Engine { engine: "ffmpeg".into(), message: e.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> FfmpegEngine {
        FfmpegEngine::new()
    }

    #[test]
    fn probe_available_when_binary_present() {
        let e = engine();
        let p = e.probe();
        // 构建机上有 engines/windows 时应为 true；无二进制时必须是 EngineMissing 而非假装可用
        if e.ffmpeg().map(|x| x.exists()).unwrap_or(false) {
            assert!(p.available);
            assert!(p.version.is_some());
        } else {
            assert!(!p.available);
            assert_eq!(p.state, SupportState::EngineMissing);
        }
    }

    #[test]
    fn wav_to_mp3_real_transcode() {
        let e = engine();
        if !e.ffmpeg().map(|x| x.exists()).unwrap_or(false) {
            eprintln!("skip: ffmpeg binary not present");
            return;
        }
        let dir = std::env::temp_dir().join("fw_media_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("tone.wav");
        let mp3 = dir.join("tone.mp3");
        let _ = std::fs::remove_file(&mp3);
        // 先生成 wav（pcm），再走 Adapter 转 mp3 —— 全程真实文件
        let ff = e.ffmpeg().unwrap();
        let st = engine_command(&ff)
            .args(["-y", "-f", "lavfi", "-i", "sine=frequency=880:duration=1", "-codec:a", "pcm_s16le"])
            .arg(&wav)
            .status()
            .unwrap();
        assert!(st.success());
        e.execute(&wav, &mp3, &serde_json::json!({"bitrate_kbps": 128}), &mut |_| {}, &|| false).unwrap();
        assert!(mp3.exists());
        let info = media_info(&e, &mp3).unwrap();
        assert_eq!(info["format"]["format_name"], "mp3");
    }

    #[test]
    fn lgpl_rejects_x264_param() {
        let e = engine();
        assert!(e
            .validate_params(&serde_json::json!({"video_codec": "libx264"}))
            .is_err());
        assert!(e
            .validate_params(&serde_json::json!({"video_codec": "libopenh264"}))
            .is_ok());
    }
}
