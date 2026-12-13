//! 统一错误类型（Core 层），供 UI/Engine/Platform 四层共用。

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// 引擎支持状态（任务书 3.3：不允许把未实现伪装成可用）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupportState {
    /// 已真实集成且本机可用
    Implemented,
    /// 有自动化测试覆盖
    Tested,
    /// 当前平台不支持（如 Android 无此 ABI）
    PlatformUnsupported,
    /// 引擎二进制缺失（应随包提供，缺失即损坏）
    EngineMissing,
    /// 许可证不允许分发
    LicenseRestricted,
    /// 尚未实现
    NotImplemented,
}

/// 工具分类（首页九大分类，任务书 8.1）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Image,
    Audio,
    Video,
    Document,
    Pdf,
    Archive,
    Data,
    Font,
    Other,
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("database error: {0}")]
    Database(String),

    #[error("file not found: {0}")]
    FileNotFound(PathBuf),

    #[error("unsupported format: {0}")]
    UnsupportedFormat(String),

    #[error("invalid parameter: {0}")]
    InvalidParameter(String),

    #[error("engine missing: {0}")]
    EngineMissing(String),

    #[error("engine error [{engine}]: {message}")]
    Engine { engine: String, message: String },

    #[error("task cancelled")]
    Cancelled,

    #[error("task not found: {0}")]
    TaskNotFound(String),

    #[error("serialization error: {0}")]
    Serialization(String),
}

#[cfg(feature = "with-serde-json")]
impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::Serialization(e.to_string())
    }
}

#[cfg(feature = "with-rusqlite")]
impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        AppError::Database(e.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;

/// 转为前端可展示的字符串（不暴露内部细节堆栈）。
pub fn display_error(e: &AppError) -> String {
    match e {
        AppError::Engine { engine, message } => format!("{engine} 引擎错误：{message}"),
        _ => e.to_string(),
    }
}
