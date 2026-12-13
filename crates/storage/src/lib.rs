//! SQLite 存储层：bundled SQLite（静态链接进单 EXE/APK），
//! 用 `PRAGMA user_version` 做迁移，六张表按任务书 7.5 建。

use fw_error::AppResult;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const CURRENT_VERSION: i32 = 1;

const MIGRATIONS: &[&str] = &[r#"
CREATE TABLE IF NOT EXISTS conversion_tasks (
    id            TEXT PRIMARY KEY,
    input_path    TEXT NOT NULL,
    output_path   TEXT,
    engine        TEXT NOT NULL,
    operation     TEXT NOT NULL,
    category      TEXT NOT NULL,
    params_json   TEXT NOT NULL DEFAULT '{}',
    status        TEXT NOT NULL DEFAULT 'created',
    progress      REAL NOT NULL DEFAULT 0,
    error_message TEXT,
    created_at    TEXT NOT NULL,
    started_at    TEXT,
    finished_at   TEXT
);
CREATE INDEX IF NOT EXISTS idx_tasks_status ON conversion_tasks(status);
CREATE INDEX IF NOT EXISTS idx_tasks_created ON conversion_tasks(created_at DESC);

CREATE TABLE IF NOT EXISTS conversion_history (
    id            TEXT PRIMARY KEY,
    task_id       TEXT NOT NULL,
    input_path    TEXT NOT NULL,
    output_path   TEXT,
    engine        TEXT NOT NULL,
    operation     TEXT NOT NULL,
    category      TEXT NOT NULL,
    params_json   TEXT NOT NULL DEFAULT '{}',
    status        TEXT NOT NULL,
    error_message TEXT,
    created_at    TEXT NOT NULL,
    finished_at   TEXT,
    FOREIGN KEY (task_id) REFERENCES conversion_tasks(id)
);
CREATE INDEX IF NOT EXISTS idx_history_created ON conversion_history(created_at DESC);

CREATE TABLE IF NOT EXISTS app_settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS engine_registry (
    engine_name   TEXT NOT NULL,
    platform      TEXT NOT NULL,
    version       TEXT,
    available     INTEGER NOT NULL DEFAULT 0,
    capabilities_json TEXT NOT NULL DEFAULT '{}',
    checked_at    TEXT NOT NULL,
    PRIMARY KEY (engine_name, platform)
);

CREATE TABLE IF NOT EXISTS workflow_definitions (
    id          TEXT PRIMARY KEY,
    name        TEXT NOT NULL,
    description TEXT,
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS workflow_steps (
    id            TEXT PRIMARY KEY,
    workflow_id   TEXT NOT NULL,
    step_index    INTEGER NOT NULL,
    step_type     TEXT NOT NULL,
    engine        TEXT,
    operation     TEXT,
    params_json   TEXT NOT NULL DEFAULT '{}',
    FOREIGN KEY (workflow_id) REFERENCES workflow_definitions(id) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS idx_steps_workflow ON workflow_steps(workflow_id, step_index);
"#];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskRecord {
    pub id: String,
    pub input_path: String,
    pub output_path: Option<String>,
    pub engine: String,
    pub operation: String,
    pub category: String,
    pub params_json: String,
    pub status: String,
    pub progress: f64,
    pub error_message: Option<String>,
    pub created_at: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
}

pub struct Storage {
    conn: Connection,
}

impl Storage {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        let mut s = Storage { conn };
        s.migrate()?;
        Ok(s)
    }

    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let mut s = Storage { conn };
        s.migrate()?;
        Ok(s)
    }

    fn migrate(&mut self) -> AppResult<()> {
        let version: i32 = self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version < CURRENT_VERSION {
            for sql in &MIGRATIONS[version as usize..CURRENT_VERSION as usize] {
                self.conn.execute_batch(sql)?;
            }
            self.conn
                .pragma_update(None, "user_version", CURRENT_VERSION)?;
        }
        Ok(())
    }

    /// 底层连接（供同 workspace 的 workflow 等模块建模用，UI 不直连）。
    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn user_version(&self) -> AppResult<i32> {
        Ok(self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))?)
    }

    // ---------- tasks ----------
    pub fn insert_task(&self, t: &TaskRecord) -> AppResult<()> {
        self.conn.execute(
            "INSERT INTO conversion_tasks (id,input_path,output_path,engine,operation,category,params_json,status,progress,error_message,created_at,started_at,finished_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            params![
                t.id, t.input_path, t.output_path, t.engine, t.operation,
                t.category, t.params_json, t.status, t.progress, t.error_message,
                t.created_at, t.started_at, t.finished_at
            ],
        )?;
        Ok(())
    }

    pub fn update_task_status(
        &self,
        id: &str,
        status: &str,
        progress: f64,
        error: Option<&str>,
        output_path: Option<&str>,
        finished_at: Option<&str>,
    ) -> AppResult<()> {
        let started = if status == "running" {
            Some(chrono::Utc::now().to_rfc3339())
        } else {
            None
        };
        self.conn.execute(
            "UPDATE conversion_tasks SET status=?1, progress=?2, error_message=?3,
             output_path=COALESCE(?4, output_path),
             started_at=COALESCE(?5, started_at),
             finished_at=COALESCE(?6, finished_at) WHERE id=?7",
            params![status, progress, error, output_path, started, finished_at, id],
        )?;
        Ok(())
    }

    pub fn get_task(&self, id: &str) -> AppResult<Option<TaskRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,input_path,output_path,engine,operation,category,params_json,status,progress,error_message,created_at,started_at,finished_at
             FROM conversion_tasks WHERE id=?1",
        )?;
        let mut rows = stmt.query_map(params![id], row_to_task)?;
        match rows.next() {
            Some(Ok(task)) => Ok(Some(task)),
            Some(Err(e)) => Err(e.into()),
            None => Ok(None),
        }
    }

    pub fn list_tasks(&self, limit: i64) -> AppResult<Vec<TaskRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,input_path,output_path,engine,operation,category,params_json,status,progress,error_message,created_at,started_at,finished_at
             FROM conversion_tasks ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], row_to_task)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn insert_history(&self, t: &TaskRecord) -> AppResult<()> {
        self.conn.execute(
            "INSERT INTO conversion_history (id,task_id,input_path,output_path,engine,operation,category,params_json,status,error_message,created_at,finished_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                uuid::Uuid::new_v4().to_string(),
                t.id, t.input_path, t.output_path, t.engine, t.operation,
                t.category, t.params_json, t.status, t.error_message,
                t.created_at, t.finished_at
            ],
        )?;
        Ok(())
    }

    pub fn list_history(&self, limit: i64) -> AppResult<Vec<TaskRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT id,task_id,input_path,output_path,engine,operation,category,params_json,status,error_message,created_at,finished_at
             FROM conversion_history ORDER BY created_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |row| {
            Ok(TaskRecord {
                id: row.get(0)?,
                input_path: row.get(2)?,
                output_path: row.get(3)?,
                engine: row.get(4)?,
                operation: row.get(5)?,
                category: row.get(6)?,
                params_json: row.get(7)?,
                status: row.get(8)?,
                progress: 0.0,
                error_message: row.get(9)?,
                created_at: row.get(10)?,
                started_at: None,
                finished_at: row.get(11)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // ---------- settings ----------
    pub fn set_setting(&self, key: &str, value: &str) -> AppResult<()> {
        self.conn.execute(
            "INSERT INTO app_settings(key,value) VALUES(?1,?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> AppResult<Option<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM app_settings WHERE key=?1")?;
        let rows = stmt.query_map(params![key], |r| r.get::<_, String>(0))?;
        Ok(rows.into_iter().next().transpose()?)
    }

    // ---------- engine registry ----------
    pub fn upsert_engine(
        &self,
        engine: &str,
        platform: &str,
        version: Option<&str>,
        available: bool,
        capabilities_json: &str,
    ) -> AppResult<()> {
        self.conn.execute(
            "INSERT INTO engine_registry(engine_name,platform,version,available,capabilities_json,checked_at)
             VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(engine_name,platform) DO UPDATE SET
               version=excluded.version, available=excluded.available,
               capabilities_json=excluded.capabilities_json, checked_at=excluded.checked_at",
            params![
                engine, platform, version, available as i64,
                capabilities_json, chrono::Utc::now().to_rfc3339()
            ],
        )?;
        Ok(())
    }

/// 启动恢复：上次未正常结束的 running 任务回到 created（需用户在任务中心点重试），返回恢复条数。
    pub fn recover_interrupted(&self) -> AppResult<usize> {
        let n = self.conn.execute(
            "UPDATE conversion_tasks SET status='created', progress=0 WHERE status IN ('running','queued')",
            [],
        )?;
        Ok(n)
    }

    /// 导出错误报告 JSON（任务中心一键导出：失败+取消任务与引擎状态）
    pub fn error_report(&self) -> AppResult<String> {
        let tasks = self.list_tasks(200)?;
        let failed: Vec<&TaskRecord> = tasks.iter().filter(|t| t.status == "failed" || t.status == "cancelled").collect();
        let report = serde_json::json!({
            "generated_at": chrono::Utc::now().to_rfc3339(),
            "failed_count": failed.len(),
            "failed": failed.iter().map(|t| serde_json::json!({
                "id": t.id, "input": t.input_path, "engine": t.engine,
                "operation": t.operation, "status": t.status,
                "error": t.error_message, "created_at": t.created_at,
                "finished_at": t.finished_at,
            })).collect::<Vec<_>>(),
            "tables": self.count_tables()?,
        });
        Ok(serde_json::to_string_pretty(&report)?)
    }

    pub fn count_tables(&self) -> AppResult<Vec<(String, i64)>> {
        let names = [
            "conversion_tasks",
            "conversion_history",
            "app_settings",
            "engine_registry",
            "workflow_definitions",
            "workflow_steps",
        ];
        let mut out = Vec::new();
        for n in names {
            let c: i64 = self
                .conn
                .query_row(&format!("SELECT COUNT(*) FROM {n}"), [], |r| r.get(0))?;
            out.push((n.to_string(), c));
        }
        Ok(out)
    }
}

fn row_to_task(row: &rusqlite::Row) -> rusqlite::Result<TaskRecord> {
    Ok(TaskRecord {
        id: row.get(0)?,
        input_path: row.get(1)?,
        output_path: row.get(2)?,
        engine: row.get(3)?,
        operation: row.get(4)?,
        category: row.get(5)?,
        params_json: row.get(6)?,
        status: row.get(7)?,
        progress: row.get(8)?,
        error_message: row.get(9)?,
        created_at: row.get(10)?,
        started_at: row.get(11)?,
        finished_at: row.get(12)?,
    })
}

pub fn new_task(
    input: &str,
    output: Option<String>,
    engine: &str,
    operation: &str,
    category: &str,
    params_json: &str,
) -> TaskRecord {
    TaskRecord {
        id: uuid::Uuid::new_v4().to_string(),
        input_path: input.to_string(),
        output_path: output,
        engine: engine.to_string(),
        operation: operation.to_string(),
        category: category.to_string(),
        params_json: params_json.to_string(),
        status: "created".to_string(),
        progress: 0.0,
        error_message: None,
        created_at: chrono::Utc::now().to_rfc3339(),
        started_at: None,
        finished_at: None,
    }
}

/// 任务状态枚举（任务书 7.3）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Created,
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl TaskStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            TaskStatus::Created => "created",
            TaskStatus::Queued => "queued",
            TaskStatus::Running => "running",
            TaskStatus::Completed => "completed",
            TaskStatus::Failed => "failed",
            TaskStatus::Cancelled => "cancelled",
        }
    }
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Cancelled
        )
    }
}

// rusqlite::Error -> AppError 的转换在 fw-error（with-rusqlite feature）里，满足孤儿规则。

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migration_creates_six_tables() {
        let s = Storage::open_in_memory().unwrap();
        assert_eq!(s.user_version().unwrap(), CURRENT_VERSION);
        let counts = s.count_tables().unwrap();
        assert_eq!(counts.len(), 6);
        assert!(counts.iter().all(|(_, c)| *c == 0));
    }

    #[test]
    fn task_lifecycle_persists() {
        let s = Storage::open_in_memory().unwrap();
        let mut t = new_task("a.png", Some("a.jpg".into()), "image", "convert", "image", "{}");
        s.insert_task(&t).unwrap();
        s.update_task_status(&t.id, "running", 0.5, None, None, None)
            .unwrap();
        let got = s.get_task(&t.id).unwrap().unwrap();
        assert_eq!(got.status, "running");
        assert_eq!(got.progress, 0.5);
        assert!(got.started_at.is_some());
        t.status = "failed".into();
        t.error_message = Some("boom".into());
        t.finished_at = Some(chrono::Utc::now().to_rfc3339());
        s.update_task_status(&t.id, "failed", 0.5, Some("boom"), None, t.finished_at.as_deref())
            .unwrap();
        s.insert_history(&s.get_task(&t.id).unwrap().unwrap()).unwrap();
        assert_eq!(s.list_history(10).unwrap().len(), 1);
    }

#[test]
    fn recovery_resets_running_and_report() {
        let s = Storage::open_in_memory().unwrap();
        let t = new_task("a.png", None, "image", "convert", "image", "{}");
        s.insert_task(&t).unwrap();
        s.update_task_status(&t.id, "running", 0.4, None, None, None).unwrap();
        let n = s.recover_interrupted().unwrap();
        assert_eq!(n, 1);
        assert_eq!(s.get_task(&t.id).unwrap().unwrap().status, "created");
        // 失败任务进报告
        s.update_task_status(&t.id, "failed", 0.0, Some("boom"), None, Some("2026-01-01T00:00:00Z")).unwrap();
        let rep = s.error_report().unwrap();
        assert!(rep.contains("boom") && rep.contains("failed_count"));
    }

    #[test]
    fn settings_roundtrip_and_cancel_state() {
        let s = Storage::open_in_memory().unwrap();
        s.set_setting("concurrency", "2").unwrap();
        assert_eq!(s.get_setting("concurrency").unwrap().as_deref(), Some("2"));
        assert_eq!(TaskStatus::Cancelled.as_str(), "cancelled");
        assert!(TaskStatus::Cancelled.is_terminal());
        assert!(!TaskStatus::Running.is_terminal());
    }
}
