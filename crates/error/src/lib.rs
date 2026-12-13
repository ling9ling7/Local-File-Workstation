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

    /// 输出会覆盖既有文件且未获确认（P2-1）：前端收到后应弹确认再以 allow_overwrite 重试。
    #[error("output would overwrite existing file: {0}")]
    OverwriteRefused(PathBuf),
}

/// 输出覆盖保护（Phase 5 P2-1）：所有转换器写输出前必过这一关。
/// - output 与任一 input 是同一文件（canonicalize 后相等）→ 无条件拒绝（原地转换毁原文件）；
/// - output 已存在且 `allow_overwrite=false` → OverwriteRefused，等前端确认；
/// - output 不存在或已确认 → 放行。
pub fn ensure_output_safe(
    inputs: &[std::path::PathBuf],
    output: &std::path::Path,
    allow_overwrite: bool,
) -> AppResult<()> {
    let out_canon = output
        .canonicalize()
        .unwrap_or_else(|_| output.to_path_buf());
    for input in inputs {
        let in_canon = input
            .canonicalize()
            .unwrap_or_else(|_| input.to_path_buf());
        if in_canon == out_canon {
            return Err(AppError::InvalidParameter(format!(
                "输出路径与输入文件相同，拒绝原地覆盖：{}（请换一个输出路径）",
                output.display()
            )));
        }
    }
    if output.exists() && !allow_overwrite {
        return Err(AppError::OverwriteRefused(output.to_path_buf()));
    }
    Ok(())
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


#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn output_guard_same_path_and_exists() {
        let dir = std::env::temp_dir().join("fw_guard_tests");
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("in.txt");
        std::fs::File::create(&input).unwrap().write_all(b"x").unwrap();
        // 同路径：无条件拒绝
        assert!(ensure_output_safe(std::slice::from_ref(&input), &input, true).is_err());
        let out = dir.join("out.txt");
        std::fs::File::create(&out).unwrap().write_all(b"old").unwrap();
        // 已存在未确认：OverwriteRefused
        assert!(matches!(
            ensure_output_safe(std::slice::from_ref(&input), &out, false),
            Err(AppError::OverwriteRefused(_))
        ));
        // 已确认放行
        assert!(ensure_output_safe(std::slice::from_ref(&input), &out, true).is_ok());
        // 不存在放行
        assert!(ensure_output_safe(&[input], &dir.join("new.txt"), false).is_ok());
    }
}
