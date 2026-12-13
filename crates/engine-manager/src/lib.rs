//! Engine Adapter 统一接口与能力注册（任务书 3.3 / 7.2）。
//! 所有引擎必须经此接口调用，UI 不得直连底层；引擎之间不得互相依赖。

use fw_error::{AppError, AppResult, SupportState};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// 一次引擎探测结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineProbe {
    pub engine: String,
    pub version: Option<String>,
    pub available: bool,
    /// capability 名 -> 是否可用（只填真实探测过的）
    pub capabilities: HashMap<String, bool>,
    pub state: SupportState,
    pub note: String,
}

/// 引擎统一适配接口。实现方必须是真实引擎（Rust crate 或随包二进制），
/// 禁止用 Mock 冒充正式功能（Mock 只能用于自动化测试）。
pub trait EngineAdapter: Send + Sync {
    /// 引擎名，如 "image"、"ffmpeg"
    fn name(&self) -> &str;
    /// 引擎版本（真实查询，不得伪造）
    fn version(&self) -> String;
    /// 能力探测：返回每个能力是否真实可用
    fn probe(&self) -> EngineProbe;
    /// 输入文件验证（存在、格式可读）
    fn validate_input(&self, path: &Path) -> AppResult<()>;
    /// 参数验证（在真正执行前拦截非法参数）
    fn validate_params(&self, params: &serde_json::Value) -> AppResult<()>;
    /// 执行一次转换。`progress` 回调报 0.0..1.0；`cancelled` 为 true 时应尽快中止。
    fn execute(
        &self,
        input: &Path,
        output: &Path,
        params: &serde_json::Value,
        progress: &mut dyn FnMut(f64),
        cancelled: &dyn Fn() -> bool,
    ) -> AppResult<()>;
    /// 输出文件验证（存在且可再读回）
    fn validate_output(&self, path: &Path) -> AppResult<()>;
}

/// 能力注册表：启动时探测，把结果落库并供 UI 动态展示。
#[derive(Debug, Default)]
pub struct CapabilityRegistry {
    engines: HashMap<String, EngineProbe>,
}

impl CapabilityRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, probe: EngineProbe) {
        self.engines.insert(probe.engine.clone(), probe);
    }

    pub fn get(&self, engine: &str) -> Option<&EngineProbe> {
        self.engines.get(engine)
    }

    pub fn list(&self) -> Vec<&EngineProbe> {
        self.engines.values().collect()
    }

    pub fn is_available(&self, engine: &str) -> bool {
        self.engines
            .get(engine)
            .map(|p| p.available)
            .unwrap_or(false)
    }

    pub fn has_capability(&self, engine: &str, capability: &str) -> bool {
        self.engines
            .get(engine)
            .and_then(|p| p.capabilities.get(capability))
            .copied()
            .unwrap_or(false)
    }

    pub fn require(&self, engine: &str) -> AppResult<&EngineProbe> {
        self.engines
            .get(engine)
            .ok_or_else(|| AppError::EngineMissing(engine.to_string()))
    }
}

pub fn platform_name() -> &'static str {
    if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "unknown"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_probe_semantics() {
        let mut r = CapabilityRegistry::new();
        let mut caps = HashMap::new();
        caps.insert("image_convert".to_string(), true);
        caps.insert("video_convert".to_string(), false);
        r.register(EngineProbe {
            engine: "image".into(),
            version: Some("0.25".into()),
            available: true,
            capabilities: caps,
            state: SupportState::Tested,
            note: "test".into(),
        });
        assert!(r.is_available("image"));
        assert!(r.has_capability("image", "image_convert"));
        assert!(!r.has_capability("image", "video_convert"));
        assert!(!r.is_available("ffmpeg"));
        assert!(r.require("ffmpeg").is_err());
    }
}
