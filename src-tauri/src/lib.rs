//! Tauri 外壳（Platform 层）：只做窗口/命令转发，业务全走 Core crate。

use fw_converters_image::ImageEngine;
use fw_engine_manager::{platform_name, EngineAdapter};
use fw_storage::{Storage, TaskRecord};
use fw_task_manager::TaskManager;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::Manager;

mod ffmpeg_bundle;
mod fileaccess_plugin;

pub struct AppState {
    pub storage: Arc<Mutex<Storage>>,
    pub tasks: Arc<TaskManager>,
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
    // 便携模式：EXE 同目录下存在 FileWorkstation_Data/ 或用户手动创建了该标记目录时用它；
    // 否则用系统 AppData（独立模式）。单 EXE 本体不写全局注册表。
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let exe_dir = exe.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."));
    let portable = exe_dir.join("FileWorkstation_Data");
    if portable.is_dir() {
        return (portable, true);
    }
    let appdata = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| exe_dir.clone());
    (appdata.join("FileWorkstation"), false)
}

fn open_state() -> Result<AppState, String> {
    let (dir, _portable) = data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let db_path = dir.join("workstation.db");
    let storage = Storage::open(&db_path).map_err(|e| e.to_string())?;
    let storage = Arc::new(Mutex::new(storage));
    let tasks = Arc::new(TaskManager::new(
        Arc::clone(&storage),
        fw_task_manager::TaskConfig::default(),
    ));
    Ok(AppState { storage, tasks })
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

#[tauri::command]
fn detect_files(paths: Vec<String>) -> Result<Vec<fw_file_detection::DetectedFile>, String> {
    let mut out = Vec::new();
    for p in paths {
        let d = fw_file_detection::detect_file(std::path::Path::new(&p)).map_err(|e| e.to_string())?;
        out.push(d);
    }
    Ok(out)
}

#[tauri::command]
fn image_info_cmd(path: String) -> Result<serde_json::Value, String> {
    fw_converters_image::image_info(std::path::Path::new(&path)).map_err(|e| e.to_string())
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
    let out_path = PathBuf::from(&output);
    let in_path = PathBuf::from(&input);
    let task_id = task.id.clone();
    let st_tasks = {
        let st = app.state::<AppState>();
        Arc::clone(&st.tasks)
    };
    let done = tauri::async_runtime::spawn_blocking(move || {
        st_tasks
            .run_task(&task_id, |cancelled, progress| {
                engine.execute(&in_path, &out_path, &params, progress, cancelled)
            })
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(done)
}

#[tauri::command]
fn list_engines_full() -> Result<Vec<EngineInfo>, String> {
    // 供设置页完整展示（含 ffmpeg 探测版本）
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
    Ok(out)
}

#[tauri::command]
async fn convert_media(
    app: tauri::AppHandle,
    input: String,
    output: String,
    params: Option<serde_json::Value>,
) -> Result<TaskRecord, String> {
    let params = params.unwrap_or_else(|| serde_json::json!({}));
    let detected = fw_file_detection::detect_file(std::path::Path::new(&input))
        .map_err(|e| e.to_string())?;
    let category = match detected.category {
        fw_error::Category::Audio => "audio",
        fw_error::Category::Video => "video",
        _ => "other",
    };
    let task = state_str(&app, |st| {
        st.tasks
            .create(&input, Some(output.clone()), "ffmpeg", "convert", category, &params.to_string())
            .map_err(|e| e.to_string())
    })?;
    let engine = fw_converters_media::FfmpegEngine::new();
    let out_path = PathBuf::from(&output);
    let in_path = PathBuf::from(&input);
    let task_id = task.id.clone();
    let st_tasks = {
        let st = app.state::<AppState>();
        Arc::clone(&st.tasks)
    };
    let done = tauri::async_runtime::spawn_blocking(move || {
        st_tasks
            .run_task(&task_id, |cancelled, progress| {
                engine.execute(&in_path, &out_path, &params, progress, cancelled)
            })
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok(done)
}

#[tauri::command]
fn media_info(path: String) -> Result<serde_json::Value, String> {
    let engine = fw_converters_media::FfmpegEngine::new();
    fw_converters_media::media_info(&engine, std::path::Path::new(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
fn pdf_info(path: String) -> Result<fw_converters_pdf::PdfInfo, String> {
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
fn font_info(path: String) -> Result<fw_converters_font::FontInfo, String> {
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
fn hash_files(paths: Vec<String>, algo: Option<String>) -> Result<Vec<fw_hash_tool::HashResult>, String> {
    let algo = match algo.as_deref() {
        None => None,
        Some(s) => Some(
            fw_hash_tool::Algo::from_str(s)
                .ok_or_else(|| format!("未知哈希算法: {s}"))?,
        ),
    };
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
    state_str(&app, |st| st.storage.lock().unwrap().set_setting(&key, &value).map_err(|e| e.to_string()))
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if !webview2_available() {
        show_missing_webview2_and_exit();
    }
    let state = open_state().expect("初始化数据库失败");
    // FFmpeg 首启解压复用：已解压直接用；无嵌入资源（开发构建）走 engines/windows 定位
    // 任务恢复：上次未正常结束的 running/queued 回退为 created（不自动重跑，用户在任务中心点重试）
    if let Ok(n) = state.tasks.recover_interrupted() {
        if n > 0 {
            eprintln!("已恢复 {n} 个未完成任务到 created 状态（任务中心可重试）");
        }
    }
    match ffmpeg_bundle::ensure_ffmpeg_extracted(&data_dir().0) {
        ffmpeg_bundle::BundleState::Ready(bin) => {
            unsafe { std::env::set_var("FW_FFMPEG_DIR", &bin) }; // 启动早期单线程设置，后续只读
        }
        ffmpeg_bundle::BundleState::Corrupt(m) => {
            eprintln!("FFmpeg 资源异常：{m}");
        }
        ffmpeg_bundle::BundleState::NotBundled => {}
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(fileaccess_plugin::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            app_info,
            list_engines,
            detect_files,
            image_info_cmd,
            list_tasks,
            list_history,
            cancel_task,
            retry_task,
            convert_image,
            convert_media,
            media_info,
            list_engines_full,
            pdf_info,
            pdf_merge,
            pdf_extract,
            pdf_split,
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
