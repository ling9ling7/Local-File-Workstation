//! Android SAF 写回插件（Rust 端）：把临时文件拷回 content:// URI。
//! 桌面端是直写实现；Android 经 Kotlin FileAccessPlugin 流式拷贝（mobile 方法桌面不存在，故 cfg 隔离）。

use serde::{Deserialize, Serialize};
use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};
#[cfg(target_os = "android")]
use tauri::Manager;

#[derive(Serialize)]
struct CopyArgs {
    #[serde(rename = "localPath")]
    local_path: String,
    uri: String,
}

#[derive(Debug, Deserialize)]
struct CopyResult {
    bytes: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct UriTempResult {
    path: Option<String>,
    #[allow(dead_code)]
    bytes: Option<u64>,
}

/// Android 专用句柄（桌面无此类型成员）。
#[cfg(target_os = "android")]
pub struct FileAccess<R: Runtime>(tauri::plugin::PluginHandle<R>);

#[cfg(target_os = "android")]
impl<R: Runtime> Clone for FileAccess<R> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

#[cfg(target_os = "android")]
impl<R: Runtime> FileAccess<R> {
    pub fn copy_to_uri(&self, local: &std::path::Path, uri: &str) -> Result<u64, String> {
        let args = CopyArgs {
            local_path: local.to_string_lossy().into_owned(),
            uri: uri.to_string(),
        };
        let res: CopyResult = self
            .0
            .run_mobile_plugin("copyToUri", args)
            .map_err(|e| format!("copyToUri 失败: {e}"))?;
        Ok(res.bytes.unwrap_or(0))
    }

    pub fn uri_to_temp(&self, uri: &str) -> Result<String, String> {
        let args = CopyArgs {
            local_path: String::new(),
            uri: uri.to_string(),
        };
        let res: UriTempResult = self
            .0
            .run_mobile_plugin("uriToTemp", args)
            .map_err(|e| format!("uriToTemp 失败: {e}"))?;
        res.path.ok_or_else(|| "uriToTemp 未返回路径".to_string())
    }

    pub fn external_pictures_path(&self) -> Result<String, String> {
        let res: UriTempResult = self
            .0
            .run_mobile_plugin("externalPicturesPath", ())
            .map_err(|e| format!("externalPicturesPath 失败: {e}"))?;
        res.path
            .ok_or_else(|| "externalPicturesPath 未返回路径".to_string())
    }
}

pub fn init() -> TauriPlugin<tauri::Wry> {
    Builder::new("fileaccess")
        .invoke_handler(tauri::generate_handler![copy_to_uri_cmd, uri_to_temp_cmd])
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            {
                let handle = api.register_android_plugin(
                    "com.fileworkstation.app",
                    "FileAccessPlugin",
                )?;
                app.manage(FileAccess(handle));
            }
            #[cfg(not(target_os = "android"))]
            {
                let _ = (app, api);
            }
            Ok(())
        })
        .build()
}

#[tauri::command]
fn copy_to_uri_cmd(app: tauri::AppHandle, local_path: String, uri: String) -> Result<u64, String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        let plugin = app.state::<FileAccess<tauri::Wry>>();
        return plugin.copy_to_uri(std::path::Path::new(&local_path), &uri);
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        std::fs::copy(&local_path, &uri).map_err(|e| e.to_string())
    }
}

#[tauri::command]
fn uri_to_temp_cmd(app: tauri::AppHandle, uri: String) -> Result<String, String> {
    #[cfg(target_os = "android")]
    {
        use tauri::Manager;
        let plugin = app.state::<FileAccess<tauri::Wry>>();
        return plugin.uri_to_temp(&uri);
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = app;
        Ok(uri)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn copy_args_serialize_keys() {
        let a = super::CopyArgs {
            local_path: "/tmp/x".into(),
            uri: "content://x".into(),
        };
        let v = serde_json::to_value(&a).unwrap();
        assert_eq!(v["localPath"], "/tmp/x");
        assert_eq!(v["uri"], "content://x");
    }
}
