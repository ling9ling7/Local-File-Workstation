//! 工作流基础模型（任务书 7.4）+ 执行器（Phase 3，见 runner）。

pub mod runner;

use fw_storage::Storage;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowDefinition {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub steps: Vec<WorkflowStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowStep {
    pub id: String,
    pub index: usize,
    /// identify / metadata / convert / verify / report 等
    pub step_type: String,
    pub engine: Option<String>,
    pub operation: Option<String>,
    pub params: serde_json::Value,
}

/// 默认管线：识别 → 元数据 → 转换 → 验证 → 报告（任务书 7.4 示例的落地形态）。
pub fn default_pipeline() -> Vec<WorkflowStep> {
    let mk = |i: usize, t: &str, e: Option<&str>, op: Option<&str>| WorkflowStep {
        id: uuid::Uuid::new_v4().to_string(),
        index: i,
        step_type: t.to_string(),
        engine: e.map(str::to_string),
        operation: op.map(str::to_string),
        params: serde_json::json!({}),
    };
    vec![
        mk(0, "identify", None, None),
        mk(1, "metadata", None, None),
        mk(2, "convert", None, None),
        mk(3, "verify", None, None),
        mk(4, "report", None, None),
    ]
}

pub struct WorkflowStore;

impl WorkflowStore {
    pub fn create(storage: &Storage, name: &str) -> fw_error::AppResult<WorkflowDefinition> {
        let now = chrono::Utc::now().to_rfc3339();
        let id = uuid::Uuid::new_v4().to_string();
        storage
            .conn()
            .execute(
                "INSERT INTO workflow_definitions(id,name,description,created_at,updated_at) VALUES(?1,?2,NULL,?3,?3)",
                rusqlite::params![id, name, now],
            )
            .map_err(|e| fw_error::AppError::Database(e.to_string()))?;
        let mut steps = default_pipeline();
        for s in &mut steps {
            s.id = uuid::Uuid::new_v4().to_string();
            storage.conn().execute(
                "INSERT INTO workflow_steps(id,workflow_id,step_index,step_type,engine,operation,params_json) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                rusqlite::params![
                    s.id, id, s.index as i64, s.step_type, s.engine, s.operation,
                    s.params.to_string()
                ],
            ).map_err(|e| fw_error::AppError::Database(e.to_string()))?;
        }
        Ok(WorkflowDefinition {
            id,
            name: name.to_string(),
            description: None,
            steps,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_pipeline_has_five_stages() {
        let steps = default_pipeline();
        assert_eq!(steps.len(), 5);
        assert_eq!(steps[2].step_type, "convert");
        assert_eq!(steps[4].step_type, "report");
    }
}
