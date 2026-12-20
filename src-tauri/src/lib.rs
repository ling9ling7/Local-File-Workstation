//! Tauri 外壳（Platform 层）：只做窗口/命令转发，业务全走 Core crate。

use fw_converters_image::ImageEngine;
use fw_converters_musicdecrypt::MusicDecryptEngine;
use fw_converters_ncm::NcmDecryptEngine;
use fw_engine_manager::{platform_name, EngineAdapter};
use fw_storage::{Storage, TaskRecord};
use fw_task_manager::TaskManager;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::Emitter;
use tauri::Manager;

mod ffmpeg_bundle;
mod fileaccess_plugin;
mod quick_args;
mod windows_integration;

pub struct AppState {
    pub storage: Arc<Mutex<Storage>>,
    pub tasks: Arc<TaskManager>,
    /// 快速转换待取批次：冷启动参数或二次唤起转发写入，前端 `take_quick_files` 取走清空。
    pub quick_pending: Mutex<quick_args::QuickBatch>,
    /// 快速转换小窗是否有转换在跑（true 时关窗需前端确认）。
    pub quick_busy: Mutex<bool>,
    /// 本次进程为冷启动快速会话（带 --quick-convert 启动）：小窗关闭后退出进程。
    pub quick_session: bool,
}

#[derive(Serialize)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub platform: String,
    pub data_dir: String,
    pub portable: bool,
    pub db_path: String,
}

#[derive(Serialize)]
pub struct EngineInfo {
    pub name: String,
    pub version: Option<String>,
    pub available: bool,
    pub state: String,
    pub capabilities: std::collections::HashMap<String, bool>,
    pub note: String,
}

fn data_dir() -> (PathBuf, bool) {
    // 便携模式：EXE 同目录下存在 FileWorkstation_Data/ 时用它（桌面）；
    // 独立模式：Windows 用 %LOCALAPPDATA%/FileWorkstation，Android 用 app files 目录。
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let exe_dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    let portable = exe_dir.join("FileWorkstation_Data");
    if portable.is_dir() {
        return (portable, true);
    }
    #[cfg(target_os = "android")]
    {
        // Android：应用私有 files 目录（通过当前进程的工作目录不可靠，走 /data/data/<pkg>/files 约定路径，
        // 由 Tauri 的 app_data_dir 在 setup 后覆盖；此处先以 exe 同级 files 兜底，open_state_open 会再纠正）
    }
    if let Some(appdata) = std::env::var_os("LOCALAPPDATA") {
        return (PathBuf::from(appdata).join("FileWorkstation"), false);
    }
    #[cfg(target_os = "android")]
    {
        // 兜底：当前工作目录下的 files/（Android 进程 cwd 通常为 / 时不可写，open 失败会被上层明确提示）
        return (exe_dir.join("files"), false);
    }
    (exe_dir.clone(), false)
}

/// setup 阶段用 Tauri 官方 API 取得正确数据目录并纠正（桌面与 Android 共用）。
fn resolve_data_dir(app: &tauri::AppHandle) -> PathBuf {
    if let Ok(d) = app.path().app_data_dir() {
        return match app.path().app_local_data_dir() {
            Ok(local) if local.join("workstation.db").exists() => local,
            _ => d,
        };
    }
    data_dir().0
}

fn open_state() -> Result<AppState, String> {
    open_state_at(&data_dir().0)
}

fn open_state_at(dir: &std::path::Path) -> Result<AppState, String> {
    let dir = dir.to_path_buf();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let db_path = dir.join("workstation.db");
    let storage = Storage::open(&db_path).map_err(|e| e.to_string())?;
    let storage = Arc::new(Mutex::new(storage));
    let tasks = Arc::new(TaskManager::new(
        Arc::clone(&storage),
        fw_task_manager::TaskConfig::default(),
    ));
    let initial_concurrency = storage
        .lock()
        .unwrap()
        .get_setting("concurrency")
        .ok()
        .flatten()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(2);
    tasks.set_max_concurrency(initial_concurrency);
    Ok(AppState {
        storage,
        tasks,
        quick_pending: Mutex::new(quick_args::QuickBatch::default()),
        quick_busy: Mutex::new(false),
        quick_session: false,
    })
}

fn state_str<T, F: FnOnce(&AppState) -> Result<T, String>>(app: &tauri::AppHandle, f: F) -> Result<T, String> {
    let st = app.state::<AppState>();
    f(&st)
}

#[tauri::command]
fn app_info(app: tauri::AppHandle) -> Result<AppInfo, String> {
    let (dir, portable) = data_dir();
    let db_path = dir.join("workstation.db").to_string_lossy().into_owned();
    let _ = app;
    Ok(AppInfo {
        name: "Local File Workstation".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        platform: platform_name().into(),
        data_dir: dir.to_string_lossy().into_owned(),
        portable,
        db_path,
    })
}

#[tauri::command]
fn list_engines() -> Result<Vec<EngineInfo>, String> {
    let probe = ImageEngine.probe();
    Ok(vec![EngineInfo {
        name: probe.engine,
        version: probe.version,
        available: probe.available,
        state: format!("{:?}", probe.state),
        capabilities: probe.capabilities,
        note: probe.note,
    }])
}

/// Android content:// 归一化（P1-1 修复）：dialog 插件在新系统上对 Photopicker URI
/// 查不到 _data 列会返回空路径，Rust 拿到空路径报 os error 2。
/// 这里统一拦截：content:// 开头先经 Kotlin 桥拷到 cache 临时文件；普通路径直通。
/// 桌面端 uri_to_temp 是恒等实现（原样返回），行为不变。
fn normalize_input(app: &tauri::AppHandle, raw: &str) -> Result<String, String> {
    if raw.starts_with("content://") {
        #[cfg(target_os = "android")]
        {
            use tauri::Manager;
            if let Some(plugin) = app.try_state::<fileaccess_plugin::FileAccess<tauri::Wry>>() {
                return plugin.uri_to_temp(raw);
            }
        }
        return Err(format!("无法读取系统选择的文件（URI 未转换为本地路径）：{raw}"));
    }
    if raw.trim().is_empty() {
        return Err("文件路径为空（选择器未返回可用路径，请重试）".into());
    }
    Ok(raw.to_string())
}

/// 输出归一化（Android 保存场景）：content:// 不能当路径写，
/// 先落到数据目录 tmp_out/ 临时文件，转换成功后经 Kotlin 桥流式拷回目标 URI。
/// 返回 (实际写入路径, 需回拷的 URI?)。桌面端恒为 (原路径, None)。空输出沿用原值（各命令自有报错）。
fn resolve_output(app: &tauri::AppHandle, output: &str) -> Result<(PathBuf, Option<String>), String> {
    if output.starts_with("content://") {
        let dir = resolve_data_dir(app).join("tmp_out");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        // 用 URI 尾段做文件名（无扩展名时补 .out）
        let tail = output.rsplit('/').next().unwrap_or("output.bin");
        let safe: String = tail.chars().map(|c| if c.is_alphanumeric() || "._-".contains(c) { c } else { '_' }).collect();
        let name = if safe.contains('.') { safe } else { format!("{safe}.out") };
        Ok((dir.join(name), Some(output.to_string())))
    } else {
        Ok((PathBuf::from(output), None))
    }
}

fn copy_back_if_needed(app: &tauri::AppHandle, actual: &PathBuf, uri: Option<String>) -> Result<(), String> {
    if let Some(u) = uri {
        // 复用 fileaccess 插件命令逻辑：Kotlin 侧 copyToUri 流式拷贝
        #[cfg(target_os = "android")]
        {
            use tauri::Manager;
            if let Some(plugin) = app.try_state::<fileaccess_plugin::FileAccess<tauri::Wry>>() {
                plugin.copy_to_uri(actual, &u)?;
                return Ok(());
            }
            return Err("Android 文件写回插件不可用".into());
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = (actual, u);
            Ok(())
        }
    } else {
        Ok(())
    }
}

fn normalize_inputs(app: &tauri::AppHandle, raws: &[String]) -> Result<Vec<String>, String> {
    raws.iter().map(|r| normalize_input(app, r)).collect()
}

/// 输出路径唯一化：已存在时依次加 `_1`、`_2`…（批量转换重名自动编号，不弹覆盖确认）。
#[tauri::command]
fn unique_output_path(path: String) -> String {
    let p = std::path::PathBuf::from(&path);
    if !p.exists() {
        return path;
    }
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output".to_string());
    let ext = p
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    let dir = p.parent().map(|d| d.to_path_buf()).unwrap_or_default();
    let mut n = 1u32;
    loop {
        let cand = dir.join(format!("{stem}_{n}{ext}"));
        if !cand.exists() {
            return cand.to_string_lossy().into_owned();
        }
        n += 1;
    }
}

/// 默认输出目录（Android 无目录选择器，批量输出固定到 app 专属外部 Pictures；
/// 桌面端前端不调用本命令，这里兜底返回数据目录下的 output 子目录）。
#[tauri::command]
fn default_output_dir(app: tauri::AppHandle) -> Result<String, String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        if let Some(plugin) = app.try_state::<fileaccess_plugin::FileAccess<tauri::Wry>>() {
            let dir = plugin.external_pictures_path()?;
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            return Ok(dir);
        }
        return Err("Android 默认输出目录不可用".into());
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok("output".to_string())
    }
}

#[tauri::command]
fn detect_files(app: tauri::AppHandle, paths: Vec<String>) -> Result<Vec<fw_file_detection::DetectedFile>, String> {
    let paths = normalize_inputs(&app, &paths)?;
    let mut out = Vec::new();
    for p in paths {
        let d = fw_file_detection::detect_file(std::path::Path::new(&p)).map_err(|e| e.to_string())?;
        out.push(d);
    }
    Ok(out)
}

#[tauri::command]
fn image_info_cmd(app: tauri::AppHandle, path: String) -> Result<serde_json::Value, String> {
    let path = normalize_input(&app, &path)?;
    fw_converters_image::image_info(std::path::Path::new(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn exif_info_cmd(app: tauri::AppHandle, path: String) -> Result<fw_converters_image::ExifInfo, String> {
    let path = normalize_input(&app, &path)?;
    fw_converters_image::exif_info(std::path::Path::new(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn detect_encoding(app: tauri::AppHandle, paths: Vec<String>) -> Result<Vec<fw_converters_data::EncodingInfo>, String> {
    let paths = normalize_inputs(&app, &paths)?;
    let mut out = Vec::new();
    for p in &paths {
        out.push(fw_converters_data::detect_encoding(std::path::Path::new(p)).map_err(|e| e.to_string())?);
    }
    Ok(out)
}

#[tauri::command]
fn list_tasks(app: tauri::AppHandle, limit: Option<i64>) -> Result<Vec<TaskRecord>, String> {
    state_str(&app, |st| st.tasks.list(limit.unwrap_or(50)).map_err(|e| e.to_string()))
}

#[tauri::command]
fn list_history(app: tauri::AppHandle, limit: Option<i64>) -> Result<Vec<TaskRecord>, String> {
    state_str(&app, |st| {
        st.storage
            .lock()
            .unwrap()
            .list_history(limit.unwrap_or(50))
            .map_err(|e| e.to_string())
    })
}

#[tauri::command]
fn cancel_task(app: tauri::AppHandle, id: String) -> Result<(), String> {
    state_str(&app, |st| st.tasks.cancel(&id).map_err(|e| e.to_string()))
}

#[tauri::command]
fn retry_task(app: tauri::AppHandle, id: String) -> Result<TaskRecord, String> {
    state_str(&app, |st| st.tasks.retry(&id).map_err(|e| e.to_string()))
}

/// 图片转换：真实调用 image 引擎。异步命令 + spawn_blocking，
/// 并发上限由 TaskManager 信号量控制（设置页并发数），前端可多路提交不阻塞 UI。
#[tauri::command]
async fn convert_image(
    app: tauri::AppHandle,
    input: String,
    output: String,
    params: Option<serde_json::Value>,
) -> Result<TaskRecord, String> {
    let params = params.unwrap_or_else(|| serde_json::json!({}));
    let input = normalize_input(&app, &input)?;
    let (out_path, copy_back_uri) = resolve_output(&app, &output)?;
    let detected = fw_file_detection::detect_file(std::path::Path::new(&input))
        .map_err(|e| e.to_string())?;
    let category = match detected.category {
        fw_error::Category::Image => "image",
        _ => "other",
    };
    let task = state_str(&app, |st| {
        st.tasks
            .create(
                &input,
                Some(output.clone()),
                "image",
                "convert",
                category,
                &params.to_string(),
            )
            .map_err(|e| e.to_string())
    })?;
    let engine = ImageEngine;
    let in_path = PathBuf::from(&input);
    let task_id = task.id.clone();
    let st_tasks = {
        let st = app.state::<AppState>();
        Arc::clone(&st.tasks)
    };
    let out_path_main = out_path.clone();
    let done = tauri::async_runtime::spawn_blocking(move || {
        st_tasks
            .run_task(&task_id, |cancelled, progress| {
                engine.execute(&in_path, &out_path, &params, progress, cancelled)
            })
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    if done.status == "completed" {
        copy_back_if_needed(&app, &out_path_main, copy_back_uri)?;
    }
    Ok(done)
}

/// 引擎完整探测（含 ffmpeg 真实版本）。async + spawn_blocking：
/// 起子进程探测放线程池，主线程不堵（首启杀软扫描慢也不假死）。
#[tauri::command]
async fn list_engines_full() -> Result<Vec<EngineInfo>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut out = list_engines()?;
        let probe = fw_converters_media::FfmpegEngine::new().probe();
        out.push(EngineInfo {
            name: probe.engine,
            version: probe.version,
            available: probe.available,
            state: format!("{:?}", probe.state),
            capabilities: probe.capabilities,
            note: probe.note,
        });
        Ok::<Vec<EngineInfo>, String>(out)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn convert_media(
    app: tauri::AppHandle,
    input: String,
    output: String,
    params: Option<serde_json::Value>,
) -> Result<TaskRecord, String> {
    let params = params.unwrap_or_else(|| serde_json::json!({}));
    let input = normalize_input(&app, &input)?;
    let (out_path, copy_back_uri) = resolve_output(&app, &output)?;
    let detected = fw_file_detection::detect_file(std::path::Path::new(&input))
        .map_err(|e| e.to_string())?;
    let category = match detected.category {
        fw_error::Category::Audio => "audio",
        fw_error::Category::Video => "video",
        _ => "other",
    };
    let is_ncm = detected.detected_format == "ncm";
    let is_musicdec =
        fw_converters_musicdecrypt::platform_of(std::path::Path::new(&input)).is_some()
            && !is_ncm;
    let engine_name = if is_ncm {
        "ncm-decrypt"
    } else if is_musicdec {
        "music-decrypt"
    } else {
        "ffmpeg"
    };
    let task = state_str(&app, |st| {
        st.tasks
            .create(&input, Some(output.clone()), engine_name, "convert", category, &params.to_string())
            .map_err(|e| e.to_string())
    })?;
    let engine = fw_converters_media::FfmpegEngine::new();
    let in_path = PathBuf::from(&input);
    let task_id = task.id.clone();
    let st_tasks = {
        let st = app.state::<AppState>();
        Arc::clone(&st.tasks)
    };
    let out_path_main = out_path.clone();
    let done = tauri::async_runtime::spawn_blocking(move || {
        st_tasks
            .run_task(&task_id, |cancelled, progress| {
                if is_ncm {
                    run_ncm_media_work(&in_path, &out_path, &params, progress, cancelled)
                } else if is_musicdec {
                    run_musicdec_media_work(&in_path, &out_path, &params, progress, cancelled)
                } else {
                    engine.execute(&in_path, &out_path, &params, progress, cancelled)
                }
            })
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    if done.status == "completed" {
        copy_back_if_needed(&app, &out_path_main, copy_back_uri)?;
    }
    Ok(done)
}

/// NCM 媒体编排：先解密，内部格式与目标一致时直写，否则解密到临时文件再走 FFmpeg 转码。
/// 目标扩展名由输出路径决定（Media 页保存对话框 / 快速转换解析后）。
fn run_ncm_media_work(
    input: &std::path::Path,
    output: &std::path::Path,
    params: &serde_json::Value,
    progress: &mut dyn FnMut(f64),
    cancelled: &dyn Fn() -> bool,
) -> fw_error::AppResult<()> {
    let target_ext = output
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let probe = fw_converters_ncm::probe_ncm(input)?;
    let inner = probe.extension.to_ascii_lowercase();
    if inner == target_ext {
        let engine = NcmDecryptEngine::new();
        engine.execute(input, output, params, progress, cancelled)
    } else {
        // 转码：解密到临时文件（内部扩展名）→ FFmpeg → 清理临时
        let tmp = std::env::temp_dir().join(format!(
            "fw_ncm_{}.{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
            inner
        ));
        let dec = NcmDecryptEngine::new();
        let r = dec.execute(input, &tmp, &serde_json::json!({}), &mut |p| progress(p * 0.3), cancelled);
        if let Err(e) = r {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        if cancelled() {
            let _ = std::fs::remove_file(&tmp);
            return Err(fw_error::AppError::Cancelled);
        }
        let r = fw_converters_media::FfmpegEngine::new().execute(
            &tmp,
            output,
            params,
            &mut |p| progress(0.3 + p * 0.7),
            cancelled,
        );
        let _ = std::fs::remove_file(&tmp);
        r
    }
}

/// 加密音乐编排：与 NCM 同构，内部格式与目标一致时直写，否则先解密到临时文件再转码。
fn run_musicdec_media_work(
    input: &std::path::Path,
    output: &std::path::Path,
    params: &serde_json::Value,
    progress: &mut dyn FnMut(f64),
    cancelled: &dyn Fn() -> bool,
) -> fw_error::AppResult<()> {
    let target_ext = output
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let probe = fw_converters_musicdecrypt::probe_music_decrypt(input)?;
    let inner = probe.extension.to_ascii_lowercase();
    if inner == target_ext {
        MusicDecryptEngine::new().execute(input, output, params, progress, cancelled)
    } else {
        let tmp = std::env::temp_dir().join(format!(
            "fw_music_{}.{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
            inner
        ));
        let dec = MusicDecryptEngine::new();
        let r = dec.execute(input, &tmp, &serde_json::json!({}), &mut |p| progress(p * 0.3), cancelled);
        if let Err(e) = r {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        if cancelled() {
            let _ = std::fs::remove_file(&tmp);
            return Err(fw_error::AppError::Cancelled);
        }
        let r = fw_converters_media::FfmpegEngine::new().execute(
            &tmp,
            output,
            params,
            &mut |p| progress(0.3 + p * 0.7),
            cancelled,
        );
        let _ = std::fs::remove_file(&tmp);
        r
    }
}

/// NCM 探测（前端展示内部格式/元数据）。
#[tauri::command]
fn ncm_info(app: tauri::AppHandle, path: String) -> Result<fw_converters_ncm::NcmProbe, String> {
    let path = normalize_input(&app, &path)?;
    fw_converters_ncm::probe_ncm(std::path::Path::new(&path)).map_err(|e| e.to_string())
}

/// 加密音乐探测（前端展示平台/内部格式/元数据）。
#[tauri::command]
fn music_decrypt_info(
    app: tauri::AppHandle,
    path: String,
) -> Result<fw_converters_musicdecrypt::MusicProbe, String> {
    let path = normalize_input(&app, &path)?;
    fw_converters_musicdecrypt::probe_music_decrypt(std::path::Path::new(&path))
        .map_err(|e| e.to_string())
}

/// 快速转换同步核心：按「检测分类 + 目标扩展名」分发到现有引擎，全程走任务记录。
/// 命令层、无窗口直转与二次唤起直转共用；调用方决定在哪个线程执行。
fn execute_quick_convert(
    tasks: &fw_task_manager::TaskManager,
    input: &str,
    target_ext: &str,
    params: serde_json::Value,
    out_dir: Option<&std::path::Path>,
    allow_overwrite: bool,
) -> Result<TaskRecord, String> {
    let ext = target_ext.trim().trim_start_matches('.').to_ascii_lowercase();
    if ext.is_empty() {
        return Err("目标格式不能为空".into());
    }
    let in_path = PathBuf::from(input);
    if !in_path.is_file() {
        return Err(format!("源文件不存在: {input}"));
    }
    let detected =
        fw_file_detection::detect_file(&in_path).map_err(|e| e.to_string())?;
    let kind = quick_args::quick_dispatch_kind(detected.category, &ext)
        .ok_or_else(|| format!("{:?}不支持转换到 {ext}", detected.category))?;
    // original：先探头取真实扩展名再算输出名；非加密源点「original」直接拒绝
    let is_ncm = detected.detected_format == "ncm";
    let is_musicdec =
        fw_converters_musicdecrypt::platform_of(&in_path).is_some() && !is_ncm;
    let orig_probe = if kind == quick_args::QuickDispatchKind::NcmOriginal {
        if is_ncm {
            Some((
                fw_converters_ncm::probe_ncm(&in_path).map_err(|e| e.to_string())?.extension,
                "ncm-decrypt",
            ))
        } else if is_musicdec {
            Some((
                fw_converters_musicdecrypt::probe_music_decrypt(&in_path)
                    .map_err(|e| e.to_string())?
                    .extension,
                "music-decrypt",
            ))
        } else {
            return Err("仅加密音乐文件（网易云/QQ/酷狗/酷我）支持「解密为原始格式」".into());
        }
    } else {
        None
    };
    let out_path = if kind == quick_args::QuickDispatchKind::ArchiveExtract {
        quick_args::resolve_unique_dir(&in_path, out_dir)
    } else if let Some((inner_ext, _)) = &orig_probe {
        quick_args::resolve_unique_output(&in_path, inner_ext, out_dir, allow_overwrite)
    } else {
        quick_args::resolve_unique_output(&in_path, &ext, out_dir, allow_overwrite)
    };
    let output = out_path.to_string_lossy().into_owned();
    let (engine_name, category) = match kind {
        quick_args::QuickDispatchKind::Image => ("image", "image"),
        quick_args::QuickDispatchKind::Audio => ("ffmpeg", "audio"),
        quick_args::QuickDispatchKind::Video => ("ffmpeg", "video"),
        quick_args::QuickDispatchKind::Data => ("data", "data"),
        quick_args::QuickDispatchKind::Document => ("document", "document"),
        quick_args::QuickDispatchKind::PdfToText | quick_args::QuickDispatchKind::PdfCompress => {
            ("pdf", "pdf")
        }
        quick_args::QuickDispatchKind::ArchiveExtract => ("archive", "archive"),
        quick_args::QuickDispatchKind::NcmOriginal => {
            if is_ncm {
                ("ncm-decrypt", "audio")
            } else {
                ("music-decrypt", "audio")
            }
        }
    };
    // image/media 注入 format 与各自默认参数（前端已给值时不覆盖）；
    // allow_overwrite=true 才透传（编号策略已保证不冲突）。
    let mut params = params;
    if matches!(
        kind,
        quick_args::QuickDispatchKind::Image
            | quick_args::QuickDispatchKind::Audio
            | quick_args::QuickDispatchKind::Video
            | quick_args::QuickDispatchKind::NcmOriginal
    ) {
        if !params.is_object() {
            return Err("params 必须是 JSON 对象".into());
        }
        if let Some(obj) = params.as_object_mut() {
            // original 时写真实扩展名，避免把 "original" 当输出格式误转
            let fmt = if kind == quick_args::QuickDispatchKind::NcmOriginal {
                orig_probe
                    .as_ref()
                    .map(|(e, _)| e.clone())
                    .unwrap_or_else(|| ext.clone())
            } else {
                ext.clone()
            };
            obj.insert("format".into(), serde_json::json!(fmt));
            match kind {
                quick_args::QuickDispatchKind::Image => {
                    obj.entry("quality".to_string())
                        .or_insert_with(|| serde_json::json!(100));
                }
                quick_args::QuickDispatchKind::Audio => {
                    // 右键直转默认拉满：音频 320k（图片质量上方已固定 100）
                    obj.entry("bitrate_kbps".to_string())
                        .or_insert_with(|| serde_json::json!(320));
                }
                quick_args::QuickDispatchKind::Video => {
                    // CRF 10 = 近无损最高档（再低只涨体积和耗时，画质不再变）
                    obj.entry("crf".to_string())
                        .or_insert_with(|| serde_json::json!(10));
                }
                _ => {}
            }
            if allow_overwrite {
                obj.insert("allow_overwrite".into(), serde_json::json!(true));
            }
        }
    }
    let task = tasks
        .create(
            input,
            Some(output),
            engine_name,
            "quick-convert",
            category,
            &params.to_string(),
        )
        .map_err(|e| e.to_string())?;
    let task_id = task.id.clone();
    tasks
        .run_task(&task_id, |cancelled, progress| match kind {
            quick_args::QuickDispatchKind::Image => {
                ImageEngine.execute(&in_path, &out_path, &params, progress, cancelled)
            }
            quick_args::QuickDispatchKind::Audio | quick_args::QuickDispatchKind::Video => {
                if is_ncm {
                    run_ncm_media_work(&in_path, &out_path, &params, progress, cancelled)
                } else if is_musicdec {
                    run_musicdec_media_work(&in_path, &out_path, &params, progress, cancelled)
                } else {
                    fw_converters_media::FfmpegEngine::new()
                        .execute(&in_path, &out_path, &params, progress, cancelled)
                }
            }
            quick_args::QuickDispatchKind::NcmOriginal => {
                if is_ncm {
                    NcmDecryptEngine::new().execute(&in_path, &out_path, &params, progress, cancelled)
                } else {
                    MusicDecryptEngine::new().execute(&in_path, &out_path, &params, progress, cancelled)
                }
            }
            quick_args::QuickDispatchKind::Data => {
                if cancelled() {
                    return Err(fw_error::AppError::Cancelled);
                }
                fw_converters_data::convert_data_file_checked(
                    &in_path,
                    &out_path,
                    allow_overwrite,
                )
                .map(|_| ())
            }
            quick_args::QuickDispatchKind::Document => {
                if cancelled() {
                    return Err(fw_error::AppError::Cancelled);
                }
                fw_converters_document::convert_document(&in_path, &out_path).map(|_| ())
            }
            quick_args::QuickDispatchKind::PdfToText => {
                if cancelled() {
                    return Err(fw_error::AppError::Cancelled);
                }
                fw_converters_pdf::extract_pdf_text(&in_path, &out_path).map(|_| ())
            }
            quick_args::QuickDispatchKind::PdfCompress => {
                if cancelled() {
                    return Err(fw_error::AppError::Cancelled);
                }
                fw_converters_pdf::compress_pdf(&in_path, &out_path).map(|_| ())
            }
            quick_args::QuickDispatchKind::ArchiveExtract => {
                if cancelled() {
                    return Err(fw_error::AppError::Cancelled);
                }
                fw_converters_archive::extract_any(&in_path, &out_path).map(|_| ())
            }
        })
        .map_err(|e| e.to_string())
}

/// 快速转换统一命令（前端入口）：核心逻辑见 execute_quick_convert。
#[tauri::command]
async fn quick_convert_run(
    app: tauri::AppHandle,
    input: String,
    target_ext: String,
    params: Option<serde_json::Value>,
    out_dir: Option<String>,
    allow_overwrite: bool,
) -> Result<TaskRecord, String> {
    let input = normalize_input(&app, &input)?;
    let out_dir_path = out_dir.filter(|s| !s.trim().is_empty()).map(PathBuf::from);
    let params = params.unwrap_or_else(|| serde_json::json!({}));
    let st_tasks = {
        let st = app.state::<AppState>();
        Arc::clone(&st.tasks)
    };
    tauri::async_runtime::spawn_blocking(move || {
        execute_quick_convert(
            &st_tasks,
            &input,
            &target_ext,
            params,
            out_dir_path.as_deref(),
            allow_overwrite,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// 取走快速转换待取批次（冷启动参数或二次唤起转发），取走即清空。
/// 小窗页面挂载时调用兜底取数，与 `quick-convert:files` 事件同载荷。
#[tauri::command]
fn take_quick_files(app: tauri::AppHandle) -> quick_args::QuickBatch {
    let st = app.state::<AppState>();
    std::mem::take(&mut *st.quick_pending.lock().unwrap())
}

/// 上报快速转换小窗忙碌状态：true 时用户点关闭将被拦截并弹确认。
#[tauri::command]
fn quick_set_busy(app: tauri::AppHandle, busy: bool) {
    let st = app.state::<AppState>();
    *st.quick_busy.lock().unwrap() = busy;
}

/// 前端确认后强制关小窗：先清忙碌标记再 close（绕过确认拦截）；
/// 冷启动快速会话下 CloseRequested 处理随之 exit(0)。
#[tauri::command]
fn quick_force_close(app: tauri::AppHandle) -> Result<(), String> {
    {
        let st = app.state::<AppState>();
        *st.quick_busy.lock().unwrap() = false;
    }
    match app.get_webview_window("quick-convert") {
        Some(window) => window.close().map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

#[tauri::command]
fn shell_integration_status() -> windows_integration::ShellStatus {
    windows_integration::shell_status()
}

#[tauri::command]
fn shell_integration_enable() -> Result<windows_integration::ShellStatus, String> {
    windows_integration::shell_enable()
}

#[tauri::command]
fn shell_integration_disable() -> Result<(), String> {
    windows_integration::shell_disable()
}

#[tauri::command]
fn media_info(app: tauri::AppHandle, path: String) -> Result<serde_json::Value, String> {
    let path = normalize_input(&app, &path)?;
    let engine = fw_converters_media::FfmpegEngine::new();
    fw_converters_media::media_info(&engine, std::path::Path::new(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn pdf_info(app: tauri::AppHandle, path: String) -> Result<fw_converters_pdf::PdfInfo, String> {
    let path = normalize_input(&app, &path)?;
    fw_converters_pdf::pdf_info(std::path::Path::new(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn pdf_merge(inputs: Vec<String>, output: String) -> Result<usize, String> {
    let paths: Vec<PathBuf> = inputs.iter().map(PathBuf::from).collect();
    fw_converters_pdf::merge_pdfs(&paths, std::path::Path::new(&output)).map_err(|e| e.to_string())
}

#[tauri::command]
fn pdf_extract(input: String, output: String, pages: Vec<u32>) -> Result<usize, String> {
    fw_converters_pdf::extract_pages(
        std::path::Path::new(&input),
        std::path::Path::new(&output),
        &pages,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn pdf_split(input: String, out_dir: String) -> Result<Vec<String>, String> {
    let files = fw_converters_pdf::split_pages(
        std::path::Path::new(&input),
        std::path::Path::new(&out_dir),
    )
    .map_err(|e| e.to_string())?;
    Ok(files.into_iter().map(|p| p.to_string_lossy().into_owned()).collect())
}

#[tauri::command]
fn pdf_rotate(app: tauri::AppHandle, input: String, output: String, page: Option<u32>, degrees: i64) -> Result<usize, String> {
    let input = normalize_input(&app, &input)?;
    let (out_path, copy_back) = resolve_output(&app, &output)?;
    let n = fw_converters_pdf::rotate_pages(std::path::Path::new(&input), &out_path, page, degrees).map_err(|e| e.to_string())?;
    copy_back_if_needed(&app, &out_path, copy_back)?;
    Ok(n)
}

#[tauri::command]
fn pdf_reorder(app: tauri::AppHandle, input: String, output: String, order: Vec<u32>) -> Result<usize, String> {
    let input = normalize_input(&app, &input)?;
    let (out_path, copy_back) = resolve_output(&app, &output)?;
    let n = fw_converters_pdf::reorder_pages(std::path::Path::new(&input), &out_path, &order).map_err(|e| e.to_string())?;
    copy_back_if_needed(&app, &out_path, copy_back)?;
    Ok(n)
}

#[tauri::command]
fn pdf_extract_text(app: tauri::AppHandle, input: String, output: String) -> Result<usize, String> {
    let input = normalize_input(&app, &input)?;
    let (out_path, copy_back) = resolve_output(&app, &output)?;
    let n = fw_converters_pdf::extract_pdf_text(std::path::Path::new(&input), &out_path).map_err(|e| e.to_string())?;
    copy_back_if_needed(&app, &out_path, copy_back)?;
    Ok(n)
}

#[tauri::command]
fn pdf_compress(app: tauri::AppHandle, input: String, output: String) -> Result<fw_converters_pdf::PdfCompressResult, String> {
    let input = normalize_input(&app, &input)?;
    let (out_path, copy_back) = resolve_output(&app, &output)?;
    let r = fw_converters_pdf::compress_pdf(std::path::Path::new(&input), &out_path).map_err(|e| e.to_string())?;
    copy_back_if_needed(&app, &out_path, copy_back)?;
    Ok(r)
}

#[tauri::command]
fn data_convert(input: String, output: String) -> Result<String, String> {
    fw_converters_data::convert_data_file(
        std::path::Path::new(&input),
        std::path::Path::new(&output),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn data_validate(input: String, output: String) -> Result<String, String> {
    fw_converters_data::validate_and_format(
        std::path::Path::new(&input),
        std::path::Path::new(&output),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn archive_list(path: String) -> Result<Vec<fw_converters_archive::ArchiveEntryInfo>, String> {
    fw_converters_archive::list_archive(std::path::Path::new(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn archive_extract(path: String, dest: String) -> Result<usize, String> {
    fw_converters_archive::extract_any(std::path::Path::new(&path), std::path::Path::new(&dest))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn archive_create(inputs: Vec<String>, output: String, base: String, kind: String) -> Result<usize, String> {
    let paths: Vec<PathBuf> = inputs.iter().map(PathBuf::from).collect();
    let base_p = PathBuf::from(&base);
    let out_p = PathBuf::from(&output);
    match kind.to_ascii_lowercase().as_str() {
        "zip" => fw_converters_archive::zip_create(&paths, &out_p, &base_p).map_err(|e| e.to_string()),
        "tar" => fw_converters_archive::tar_create(&paths, &out_p, &base_p, false).map_err(|e| e.to_string()),
        "tgz" | "tar.gz" => fw_converters_archive::tar_create(&paths, &out_p, &base_p, true).map_err(|e| e.to_string()),
        other => Err(format!("不支持的打包格式: {other}（支持 zip/tar/tgz）")),
    }
}

#[tauri::command]
fn font_info(app: tauri::AppHandle, path: String) -> Result<fw_converters_font::FontInfo, String> {
    let path = normalize_input(&app, &path)?;
    fw_converters_font::font_info(std::path::Path::new(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn doc_convert(input: String, output: String) -> Result<String, String> {
    fw_converters_document::convert_document(
        std::path::Path::new(&input),
        std::path::Path::new(&output),
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn workflow_run(
    input: String,
    output: Option<String>,
    target_format: Option<String>,
) -> Result<fw_workflow::runner::WorkflowReport, String> {
    let in_p = PathBuf::from(&input);
    match (&output, &target_format) {
        (Some(o), Some(fmt)) => {
            let rule = fw_workflow::runner::ConvertRule {
                target_format: fmt.clone(),
                params: serde_json::json!({}),
            };
            fw_workflow::runner::run_pipeline(&in_p, Some(std::path::Path::new(o)), Some(&rule))
        }
        _ => fw_workflow::runner::run_pipeline(&in_p, None, None),
    }
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn workflow_batch(
    inputs: Vec<String>,
    out_dir: String,
    target_format: String,
) -> Result<Vec<fw_workflow::runner::WorkflowReport>, String> {
    let paths: Vec<PathBuf> = inputs.iter().map(PathBuf::from).collect();
    let rule = fw_workflow::runner::ConvertRule {
        target_format,
        params: serde_json::json!({}),
    };
    fw_workflow::runner::run_batch(&paths, std::path::Path::new(&out_dir), &rule)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn hash_files(app: tauri::AppHandle, paths: Vec<String>, algo: Option<String>) -> Result<Vec<fw_hash_tool::HashResult>, String> {
    let algo = match algo.as_deref() {
        None => None,
        Some(s) => Some(
            fw_hash_tool::Algo::from_str(s)
                .ok_or_else(|| format!("未知哈希算法: {s}"))?,
        ),
    };
    let paths = normalize_inputs(&app, &paths)?;
    let mut out = Vec::new();
    for p in &paths {
        let path = std::path::Path::new(p);
        match algo {
            Some(a) => out.push(
                fw_hash_tool::hash_file(path, a, &|| false).map_err(|e| e.to_string())?,
            ),
            None => out.extend(
                fw_hash_tool::hash_all(path).map_err(|e| e.to_string())?,
            ),
        }
    }
    Ok(out)
}

#[tauri::command]
fn recover_tasks(app: tauri::AppHandle) -> Result<usize, String> {
    state_str(&app, |st| st.tasks.recover_interrupted().map_err(|e| e.to_string()))
}

#[tauri::command]
fn export_error_report(app: tauri::AppHandle, path: String) -> Result<String, String> {
    let report = state_str(&app, |st| st.tasks.error_report().map_err(|e| e.to_string()))?;
    std::fs::write(&path, &report).map_err(|e| e.to_string())?;
    Ok(path)
}

#[tauri::command]
fn get_setting(app: tauri::AppHandle, key: String) -> Result<Option<String>, String> {
    state_str(&app, |st| st.storage.lock().unwrap().get_setting(&key).map_err(|e| e.to_string()))
}

#[tauri::command]
fn set_setting(app: tauri::AppHandle, key: String, value: String) -> Result<(), String> {
    state_str(&app, |st| {
        st.storage.lock().unwrap().set_setting(&key, &value).map_err(|e| e.to_string())?;
        if key == "concurrency" {
            let n = value.trim().parse::<usize>().unwrap_or(2);
            st.tasks.set_max_concurrency(n);
        }
        Ok(())
    })
}

/// 系统要求检查：WebView2 Runtime 是 Windows 系统组件（Win11 自带）。
/// 缺失时明确提示并退出——不联网下载、不静默失败（Phase 5 P1-2）。
#[cfg(target_os = "windows")]
fn webview2_available() -> bool {
    // 官方客户端 GUID {F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}，pv 值即版本
    let keys = [
        r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
    ];
    for key in keys {
        let mut hkey = std::ptr::null_mut();
        // 用 winreg 等价的 RegOpenKeyExW 最小实现（不引新依赖）
        let ret = unsafe {
            winapi_reg_open(key, &mut hkey)
        };
        if ret == 0 && !hkey.is_null() {
            unsafe { winapi_reg_close(hkey) };
            return true;
        }
    }
    false
}

#[cfg(target_os = "windows")]
unsafe fn winapi_reg_open(subkey: &str, out: &mut *mut std::ffi::c_void) -> i32 {
    // extern "system" RegOpenKeyExW 最小绑定（KEY_READ 通过 0x20019 由调用约定保证）
    unsafe extern "system" {
        fn RegOpenKeyExW(hkey: *mut std::ffi::c_void, subkey: *const u16, options: u32, sam: u32, result: *mut *mut std::ffi::c_void) -> i32;
    }
    let wide: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    const HKEY_LOCAL_MACHINE: isize = -2147483646isize; // 0x80000002 的有符号等价
    unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE as *mut _,
            wide.as_ptr(),
            0,
            0x20019,
            out,
        )
    }
}

#[cfg(target_os = "windows")]
unsafe fn winapi_reg_close(hkey: *mut std::ffi::c_void) {
    unsafe extern "system" {
        fn RegCloseKey(hkey: *mut std::ffi::c_void) -> i32;
    }
    unsafe { let _ = RegCloseKey(hkey); }
}

#[cfg(not(target_os = "windows"))]
fn webview2_available() -> bool { true }

fn show_missing_webview2_and_exit() -> ! {
    #[cfg(target_os = "windows")]
    {
        unsafe extern "system" {
            fn MessageBoxW(hwnd: *const std::ffi::c_void, text: *const u16, caption: *const u16, utype: u32) -> i32;
        }
        let text: Vec<u16> = "未检测到 Microsoft Edge WebView2 Runtime。

WebView2 是 Windows 11 自带的系统组件，通常无需安装。
如果此机器较旧或被精简，请从微软官方重新获取 WebView2 Runtime 后再运行（本应用不会自动联网下载任何组件）。

提示：也可以使用 Windows 11 原版镜像自带的 WebView2。".encode_utf16().chain(std::iter::once(0)).collect();
        let cap: Vec<u16> = "Local File Workstation".encode_utf16().chain(std::iter::once(0)).collect();
        unsafe { MessageBoxW(std::ptr::null(), text.as_ptr(), cap.as_ptr(), 0x10) };
    }
    std::process::exit(1)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
const QUICK_WINDOW_LABEL: &str = "quick-convert";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const QUICK_FILES_EVENT: &str = "quick-convert:files";
#[cfg(not(any(target_os = "android", target_os = "ios")))]
const QUICK_CONFIRM_CLOSE_EVENT: &str = "quick-convert:confirm-close";

/// 创建快速转换小窗（无边框 710×600，min 560×440，关闭按钮走前端自定义标题栏只保留一个）并挂关窗拦截：
/// 忙碌时 prevent_close 并 emit 确认事件；冷启动快速会话关闭后 exit(0)。
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn create_quick_window(app: &tauri::AppHandle) -> Result<tauri::WebviewWindow, String> {
    let window = tauri::WebviewWindowBuilder::new(
        app,
        QUICK_WINDOW_LABEL,
        tauri::WebviewUrl::App("index.html#/quick-convert".into()),
    )
    .title("快速转换")
    .decorations(false)
    .inner_size(710.0, 600.0)
    .min_inner_size(560.0, 440.0)
    .build()
    .map_err(|e| e.to_string())?;
    let app_handle = app.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
            let state = app_handle.try_state::<AppState>();
            let busy = state
                .as_ref()
                .map(|st| *st.quick_busy.lock().unwrap())
                .unwrap_or(false);
            if busy {
                api.prevent_close();
                let _ = app_handle.emit(QUICK_CONFIRM_CLOSE_EVENT, ());
                return;
            }
            let session = state.as_ref().map(|st| st.quick_session).unwrap_or(false);
            if session {
                // 延迟到本次关闭流程走完再退出（小窗关闭即结束右键快速会话）
                let handle = app_handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    handle.exit(0);
                });
            }
        }
    });
    Ok(window)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn ensure_quick_window(app: &tauri::AppHandle) -> Result<tauri::WebviewWindow, String> {
    if let Some(window) = app.get_webview_window(QUICK_WINDOW_LABEL) {
        return Ok(window);
    }
    match create_quick_window(app) {
        Ok(window) => Ok(window),
        // 并发创建竞态时已有窗口刚建好则复用
        Err(e) => app
            .get_webview_window(QUICK_WINDOW_LABEL)
            .ok_or(e),
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn focus_window(window: &tauri::WebviewWindow) {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

/// 启动竞态兜底槽：副实例在 setup 完成前到达时先存这里，setup 建窗前统一并入。
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn early_quick_batch() -> &'static std::sync::Mutex<quick_args::QuickBatch> {
    static EARLY: std::sync::OnceLock<std::sync::Mutex<quick_args::QuickBatch>> =
        std::sync::OnceLock::new();
    EARLY.get_or_init(|| std::sync::Mutex::new(quick_args::QuickBatch::default()))
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn merge_quick_batch(dst: &mut quick_args::QuickBatch, src: quick_args::QuickBatch) {
    for f in src.files {
        if !dst.files.contains(&f) {
            dst.files.push(f);
        }
    }
    for e in src.errors {
        if !dst.errors.contains(&e) {
            dst.errors.push(e);
        }
    }
}


/// 本进程持有的单实例互斥句柄（主实例存活期间不释放，进程退出由系统回收）。
#[cfg(desktop)]
static INSTANCE_MUTEX: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

/// 抢占实例互斥：返回 true 为主实例（新句柄归本进程持有），false 为已有实例在跑。
/// 仅用于无窗口直转的冷启动分流（是主实例才在进程内直接转换，不与正跑实例抢同一数据库），
/// 正式单实例转发仍由官方插件负责。
#[cfg(desktop)]
fn acquire_instance_mutex() -> bool {
    #[cfg(target_os = "windows")]
    {
        unsafe extern "system" {
            fn CreateMutexW(
                attrs: *const std::ffi::c_void,
                initial_owner: i32,
                name: *const u16,
            ) -> *mut std::ffi::c_void;
            fn GetLastError() -> u32;
            fn CloseHandle(h: *mut std::ffi::c_void) -> i32;
        }
        let name: Vec<u16> = r"Local\FileWorkstation.Singleton"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let handle = unsafe {
            CreateMutexW(
                std::ptr::null(),
                0,
                name.as_ptr(),
            )
        };
        if handle.is_null() {
            return true;
        }
        if unsafe { GetLastError() } == 183 {
            unsafe { CloseHandle(handle) };
            return false;
        }
        let _ = INSTANCE_MUTEX.set(handle as usize);
        true
    }
    #[cfg(not(target_os = "windows"))]
    {
        true
    }
}

/// 启动竞态期收到的直转请求（状态未就绪时暂存，setup 后补执行）。
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn early_direct_queue() -> &'static std::sync::Mutex<Vec<quick_args::DirectRequest>> {
    static QUEUE: std::sync::OnceLock<
        std::sync::Mutex<Vec<quick_args::DirectRequest>>,
    > = std::sync::OnceLock::new();
    QUEUE.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

enum DirectPlan {
    Convert(String, String),
    Ui(quick_args::QuickBatch),
}

/// 直转决策：单文件且格式可转 → 无窗口直转；多文件/文件夹/格式不匹配 → 界面批次。
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn plan_direct(req: &quick_args::DirectRequest) -> DirectPlan {
    let single_file = req.sources.len() == 1
        && std::path::Path::new(&req.sources[0]).is_file();
    if single_file {
        let input = &req.sources[0];
        if let Ok(detected) =
            fw_file_detection::detect_file(std::path::Path::new(input))
        {
            if quick_args::quick_dispatch_kind(detected.category, &req.format).is_some() {
                let is_original = req
                    .format
                    .trim()
                    .trim_start_matches('.')
                    .eq_ignore_ascii_case("original");
                // original 只对加密源放行无窗口直转，普通 mp3 走界面不误解密
                let is_encrypted = detected.detected_format == "ncm"
                    || fw_converters_musicdecrypt::platform_of(std::path::Path::new(input))
                        .is_some();
                if !is_original || is_encrypted {
                    return DirectPlan::Convert(input.clone(), req.format.clone());
                }
            }
        }
    }
    let mut batch = quick_args::QuickBatch::default();
    for src in &req.sources {
        if std::path::Path::new(src).is_file() {
            if !batch.files.contains(src) {
                batch.files.push(src.clone());
            }
        } else if !batch.errors.contains(src) {
            batch.errors.push(src.clone());
        }
    }
    DirectPlan::Ui(quick_args::expand_source_directories(&batch))
}

/// 无窗口直转（冷启动主实例）：初始化存储与 FFmpeg 后同步转换并退出，不创建任何窗口。
#[cfg(target_os = "windows")]
fn run_direct_headless(req: &quick_args::DirectRequest) -> Result<(), String> {
    let (dir, _portable) = data_dir();
    let state = open_state_at(&dir)?;
    let _ = state.tasks.recover_interrupted();
    match ffmpeg_bundle::ensure_ffmpeg_extracted(&dir) {
        ffmpeg_bundle::BundleState::Ready(bin) => {
            unsafe { std::env::set_var("FW_FFMPEG_DIR", &bin) };
        }
        ffmpeg_bundle::BundleState::Corrupt(m) => {
            eprintln!("FFmpeg 资源异常：{m}");
        }
        ffmpeg_bundle::BundleState::NotBundled => {}
    }
    let input = &req.sources[0];
    execute_quick_convert(
        &state.tasks,
        input,
        &req.format,
        serde_json::json!({}),
        None,
        false,
    )?;
    Ok(())
}

/// 单实例二次唤起回调：解析副实例 argv。带快速批次（有文件或有错误）→
/// 替换待取批次、确保小窗存在并聚焦、emit 事件；否则只聚焦主窗。
/// 状态未就绪（启动竞态）只入兜底槽，不在回调线程里建窗，由 setup 并入后开窗。
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn handle_second_instance(app: &tauri::AppHandle, args: Vec<String>) {
    let os_args: Vec<std::ffi::OsString> =
        args.into_iter().map(std::ffi::OsString::from).collect();
    // 无窗口直转优先：单文件可转时在本实例后台转换，不弹任何窗口；
    // 文件夹/多文件/格式不匹配回退到下面的界面批次流程。
    if let Some(direct) = quick_args::parse_direct_args(&os_args) {
        match plan_direct(&direct) {
            DirectPlan::Convert(input, format) => {
                if let Some(st) = app.try_state::<AppState>() {
                    let tasks = Arc::clone(&st.tasks);
                    drop(st);
                    tauri::async_runtime::spawn_blocking(move || {
                        let _ = execute_quick_convert(
                            &tasks,
                            &input,
                            &format,
                            serde_json::json!({}),
                            None,
                            false,
                        );
                    });
                } else {
                    early_direct_queue().lock().unwrap().push(direct);
                }
                return;
            }
            DirectPlan::Ui(ui_batch) => {
                let has_payload =
                    !ui_batch.files.is_empty() || !ui_batch.errors.is_empty();
                if has_payload {
                    if let Some(st) = app.try_state::<AppState>() {
                        *st.quick_pending.lock().unwrap() = ui_batch;
                    } else {
                        merge_quick_batch(
                            &mut *early_quick_batch().lock().unwrap(),
                            ui_batch,
                        );
                    }
                    let app_handle = app.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Ok(window) = ensure_quick_window(&app_handle) {
                            let payload = app_handle
                                .try_state::<AppState>()
                                .map(|st| st.quick_pending.lock().unwrap().clone())
                                .unwrap_or_default();
                            let _ = window.emit(QUICK_FILES_EVENT, payload);
                            focus_window(&window);
                        }
                    });
                }
                return;
            }
        }
    }
    let (quick, batch) = quick_args::parse_quick_args(&os_args);
    let batch = quick_args::expand_source_directories(&batch);
    let has_payload = quick && (!batch.files.is_empty() || !batch.errors.is_empty());
    if !has_payload {
        if let Some(main) = app.get_webview_window("main") {
            focus_window(&main);
        }
        return;
    }
    let Some(st) = app.try_state::<AppState>() else {
        merge_quick_batch(&mut *early_quick_batch().lock().unwrap(), batch);
        return;
    };
    *st.quick_pending.lock().unwrap() = batch;
    drop(st);
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        match ensure_quick_window(&app_handle) {
            Ok(window) => {
                let payload = app_handle
                    .try_state::<AppState>()
                    .map(|st| st.quick_pending.lock().unwrap().clone())
                    .unwrap_or_default();
                let _ = window.emit(QUICK_FILES_EVENT, payload);
                focus_window(&window);
            }
            Err(e) => eprintln!("快速转换窗口创建失败：{e}"),
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if !webview2_available() {
        show_missing_webview2_and_exit();
    }
    // 冷启动参数先解析：setup 据此决定隐藏主窗直达小窗（即使文件全无效也开窗展示错误）
    let cold_args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let (mut cold_quick, cold_batch_parsed) = quick_args::parse_quick_args(&cold_args);
    let mut cold_batch = quick_args::expand_source_directories(&cold_batch_parsed);
    #[cfg(desktop)]
    let is_primary_instance = acquire_instance_mutex();
    #[cfg(not(desktop))]
    let is_primary_instance = true;
    #[cfg(target_os = "windows")]
    if let Some(direct) = quick_args::parse_direct_args(&cold_args) {
        match plan_direct(&direct) {
            DirectPlan::Convert(_input, _format) => {
                if is_primary_instance {
                    // 主实例冷死直转：无窗口转换完成后直接退出。
                    // 副实例不在此处执行，继续走 Builder 由单实例插件转发给主实例后台转换。
                    match run_direct_headless(&direct) {
                        Ok(()) => return,
                        Err(e) => {
                            eprintln!("快速转换失败：{e}");
                            std::process::exit(1);
                        }
                    }
                }
            }
            DirectPlan::Ui(ui_batch) => {
                cold_quick = true;
                cold_batch = ui_batch;
            }
        }
    }
    #[allow(unused_mut)]
    let mut builder = tauri::Builder::default();
    // 单实例插件必须第一个注册：二次唤起在 setup 前即被拦截并转发 argv 到本回调
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(
            |app, args, _cwd| handle_second_instance(app, args),
        ));
    }
    builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(fileaccess_plugin::init())
        .setup(move |app| {
            // setup 里有 AppHandle：用官方 API 取得平台正确的数据目录
            // （Android 的 current_exe 在 APK 内不可写，桌面约定在 setup 后统一纠正）
            let dir = resolve_data_dir(&app.handle());
            let mut state = open_state_at(&dir).map_err(|e| {
                eprintln!("初始化失败：{e}（数据目录：{}）", dir.display());
                Box::<dyn std::error::Error>::from(e)
            })?;
            state.quick_session = cold_quick;
            *state.quick_pending.lock().unwrap() = cold_batch;
            // 启动竞态：setup 前到达的副实例批次存放在兜底槽，并入待取批次（去重保序）
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            let has_early = {
                let early =
                    std::mem::take(&mut *early_quick_batch().lock().unwrap());
                let has = !early.files.is_empty() || !early.errors.is_empty();
                if has {
                    merge_quick_batch(
                        &mut *state.quick_pending.lock().unwrap(),
                        early,
                    );
                }
                has
            };
            #[cfg(any(target_os = "android", target_os = "ios"))]
            let has_early = false;
            // 任务恢复：上次未正常结束的 running/queued 回退为 created（不自动重跑，用户在任务中心点重试）
            if let Ok(n) = state.tasks.recover_interrupted() {
                if n > 0 {
                    eprintln!("已恢复 {n} 个未完成任务到 created 状态（任务中心可重试）");
                }
            }
            // FFmpeg 首启解压复用（数据目录下 ffmpeg-bin/，复用不重解压，不联网）
            match ffmpeg_bundle::ensure_ffmpeg_extracted(&dir) {
                ffmpeg_bundle::BundleState::Ready(bin) => {
                    unsafe { std::env::set_var("FW_FFMPEG_DIR", &bin) };
                }
                ffmpeg_bundle::BundleState::Corrupt(m) => {
                    eprintln!("FFmpeg 资源异常：{m}");
                }
                ffmpeg_bundle::BundleState::NotBundled => {}
            }
            let early_directs: Vec<quick_args::DirectRequest> = {
                #[cfg(not(any(target_os = "android", target_os = "ios")))]
                {
                    std::mem::take(&mut *early_direct_queue().lock().unwrap())
                }
                #[cfg(any(target_os = "android", target_os = "ios"))]
                {
                    Vec::new()
                }
            };
            app.manage(state);
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if !early_directs.is_empty() {
                let tasks = {
                    let st = app.state::<AppState>();
                    Arc::clone(&st.tasks)
                };
                for req in early_directs {
                    let tasks = Arc::clone(&tasks);
                    tauri::async_runtime::spawn_blocking(move || {
                        if !req.sources.is_empty() {
                            let _ = execute_quick_convert(
                                &tasks,
                                &req.sources[0],
                                &req.format,
                                serde_json::json!({}),
                                None,
                                false,
                            );
                        }
                    });
                }
            }
            // 冷启动快速会话：隐藏主窗、直达小窗（WebView2/数据目录/FFmpeg 初始化已照常完成）；
            // 启动竞态到达的早期批次同样开窗，但不隐藏主窗（用户正常启动后紧跟的右键唤起）。
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            if cold_quick || has_early {
                if cold_quick {
                    if let Some(main) = app.get_webview_window("main") {
                        let _ = main.hide();
                    }
                }
                ensure_quick_window(app.handle())
                    .map_err(Box::<dyn std::error::Error>::from)?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            default_output_dir,
            unique_output_path,
            app_info,
            list_engines,
            detect_files,
            image_info_cmd,
            exif_info_cmd,
            detect_encoding,
            list_tasks,
            list_history,
            cancel_task,
            retry_task,
            convert_image,
            convert_media,
            quick_convert_run,
            take_quick_files,
            quick_set_busy,
            quick_force_close,
            shell_integration_status,
            shell_integration_enable,
            shell_integration_disable,
            media_info,
            ncm_info,
            music_decrypt_info,
            list_engines_full,
            pdf_info,
            pdf_merge,
            pdf_extract,
            pdf_split,
            pdf_rotate,
            pdf_reorder,
            pdf_extract_text,
            pdf_compress,
            data_convert,
            data_validate,
            archive_list,
            archive_extract,
            archive_create,
            font_info,
            doc_convert,
            workflow_run,
            workflow_batch,
            recover_tasks,
            export_error_report,
            hash_files,
            get_setting,
            set_setting
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
