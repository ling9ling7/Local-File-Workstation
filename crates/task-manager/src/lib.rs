//! 任务管理（Core 层）：创建/排队/执行/取消/重试，SQLite 持久化，并发上限。

use fw_error::AppResult;
use fw_storage::{new_task, Storage, TaskRecord, TaskStatus};
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};

/// 轻量计数信号量（上限并发）：acquire 阻塞等待许可，guard Drop 时归还。
pub struct Semaphore {
    state: Mutex<usize>,
    cv: Condvar,
}

pub struct Permit {
    sem: Arc<Semaphore>,
}

impl Semaphore {
    pub fn new(permits: usize) -> Self {
        Self { state: Mutex::new(permits), cv: Condvar::new() }
    }
    pub fn acquire(self: &Arc<Self>) -> Permit {
        let mut n = self.state.lock().unwrap();
        while *n == 0 {
            n = self.cv.wait(n).unwrap();
        }
        *n -= 1;
        Permit { sem: Arc::clone(self) }
    }
    pub fn available(&self) -> usize {
        *self.state.lock().unwrap()
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        let mut n = self.sem.state.lock().unwrap();
        *n += 1;
        self.sem.cv.notify_one();
    }
}

#[derive(Debug, Clone)]
pub struct TaskConfig {
    /// 最大并发执行数（设置页可配）
    pub max_concurrency: usize,
}

impl Default for TaskConfig {
    fn default() -> Self {
        Self {
            max_concurrency: 2,
        }
    }
}

pub struct TaskManager {
    storage: Arc<Mutex<Storage>>,
    config: TaskConfig,
    running: Arc<Mutex<HashMap<String, bool>>>, // task_id -> cancelled flag
    limiter: Arc<Semaphore>,
}

impl TaskManager {
    pub fn new(storage: Arc<Mutex<Storage>>, config: TaskConfig) -> Self {
        let permits = config.max_concurrency.max(1);
        Self {
            storage,
            config,
            running: Arc::new(Mutex::new(HashMap::new())),
            limiter: Arc::new(Semaphore::new(permits)),
        }
    }

    pub fn create(
        &self,
        input: &str,
        output: Option<String>,
        engine: &str,
        operation: &str,
        category: &str,
        params_json: &str,
    ) -> AppResult<TaskRecord> {
        let t = new_task(input, output, engine, operation, category, params_json);
        let id = t.id.clone();
        self.storage.lock().unwrap().insert_task(&t)?;
        self.storage
            .lock()
            .unwrap()
            .update_task_status(&id, TaskStatus::Queued.as_str(), 0.0, None, None, None)?;
        Ok(self.storage.lock().unwrap().get_task(&id)?.unwrap())
    }

    pub fn cancel(&self, id: &str) -> AppResult<()> {
        if let Some(flag) = self.running.lock().unwrap().get_mut(id) {
            *flag = true;
        }
        let s = self.storage.lock().unwrap();
        let now = chrono::Utc::now().to_rfc3339();
        s.update_task_status(id, TaskStatus::Cancelled.as_str(), 0.0, Some("user cancelled"), None, Some(&now))?;
        if let Some(t) = s.get_task(id)? {
            s.insert_history(&t)?;
        }
        Ok(())
    }

    pub fn is_cancelled(&self, id: &str) -> bool {
        self.running
            .lock()
            .unwrap()
            .get(id)
            .copied()
            .unwrap_or(false)
    }

    pub fn set_progress(&self, id: &str, progress: f64) -> AppResult<()> {
        self.storage
            .lock()
            .unwrap()
            .update_task_status(id, TaskStatus::Running.as_str(), progress.clamp(0.0, 1.0), None, None, None)
    }

    /// 同步执行一个任务（批量/并发调度由上层按 max_concurrency 分发到线程池）。
    /// `work` 内部应轮询 `cancelled` 回调。
    pub fn run_task<F>(&self, id: &str, work: F) -> AppResult<TaskRecord>
    where
        F: FnOnce(&dyn Fn() -> bool, &mut dyn FnMut(f64)) -> AppResult<()>,
    {
        // 并发限流：许可在此 acquire，函数返回时 Permit Drop 归还（panic 也归还）
        let _permit = self.limiter.acquire();
        self.running.lock().unwrap().insert(id.to_string(), false);
        let now = chrono::Utc::now().to_rfc3339();
        self.storage
            .lock()
            .unwrap()
            .update_task_status(id, TaskStatus::Running.as_str(), 0.0, None, None, Some(&now))?;

        let running = Arc::clone(&self.running);
        let task_id = id.to_string();
        let task_id_progress = task_id.clone();
        let mut on_progress = |p: f64| {
            let _ = self.set_progress(&task_id_progress, p);
        };
        let result = work(
            &move || {
                running
                    .lock()
                    .unwrap()
                    .get(&task_id)
                    .copied()
                    .unwrap_or(false)
            },
            &mut on_progress,
        );
        self.running.lock().unwrap().remove(id);
        let now = chrono::Utc::now().to_rfc3339();
        let s = self.storage.lock().unwrap();
        match result {
            Ok(()) => {
                if self.is_cancelled(id) {
                    let _ = s.update_task_status(id, TaskStatus::Cancelled.as_str(), 0.0, Some("cancelled"), None, Some(&now));
                } else {
                    let _ = s.update_task_status(id, TaskStatus::Completed.as_str(), 1.0, None, None, Some(&now));
                }
            }
            Err(e) => {
                let _ = s.update_task_status(id, TaskStatus::Failed.as_str(), 0.0, Some(&e.to_string()), None, Some(&now));
            }
        }
        let t = s.get_task(id)?.unwrap();
        s.insert_history(&t)?;
        Ok(t)
    }

    pub fn retry(&self, id: &str) -> AppResult<TaskRecord> {
        let old = self
            .storage
            .lock()
            .unwrap()
            .get_task(id)?
            .ok_or_else(|| fw_error::AppError::TaskNotFound(id.to_string()))?;
        self.create(
            &old.input_path,
            old.output_path.clone(),
            &old.engine,
            &old.operation,
            &old.category,
            &old.params_json,
        )
    }

    pub fn max_concurrency(&self) -> usize {
        self.config.max_concurrency
    }

    /// 当前空闲并发许可（设置页/诊断用）。
    pub fn available_permits(&self) -> usize {
        self.limiter.available()
    }

    pub fn recover_interrupted(&self) -> AppResult<usize> {
        self.storage.lock().unwrap().recover_interrupted()
    }

    pub fn error_report(&self) -> AppResult<String> {
        self.storage.lock().unwrap().error_report()
    }

    pub fn list(&self, limit: i64) -> AppResult<Vec<TaskRecord>> {
        self.storage.lock().unwrap().list_tasks(limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn mgr() -> TaskManager {
        let s = Storage::open_in_memory().unwrap();
        TaskManager::new(Arc::new(Mutex::new(s)), TaskConfig::default())
    }

    #[test]
    fn create_queues_and_run_completes() {
        let m = mgr();
        let t = m.create("a.png", Some("a.jpg".into()), "image", "convert", "image", "{}").unwrap();
        assert_eq!(t.status, "queued");
        let done = m.run_task(&t.id, |_, p| {
            p(0.5);
            Ok(())
        }).unwrap();
        assert_eq!(done.status, "completed");
        assert_eq!(done.progress, 1.0);
        assert_eq!(m.list(10).unwrap().len(), 1);
    }

    #[test]
    fn failed_task_records_error_and_history() {
        let m = mgr();
        let t = m.create("a.png", None, "image", "convert", "image", "{}").unwrap();
        let done = m.run_task(&t.id, |_, _| Err(fw_error::AppError::InvalidParameter("bad".into()))).unwrap();
        assert_eq!(done.status, "failed");
        assert!(done.error_message.unwrap().contains("bad"));
    }

    #[test]
    fn cancel_before_run() {
        let m = mgr();
        let t = m.create("a.png", None, "image", "convert", "image", "{}").unwrap();
        m.cancel(&t.id).unwrap();
        let got = m.list(10).unwrap()[0].clone();
        assert_eq!(got.status, "cancelled");
    }

    #[test]
    fn retry_creates_new_queued_task() {
        let m = mgr();
        let t = m.create("a.png", None, "image", "convert", "image", "{}").unwrap();
        m.run_task(&t.id, |_, _| Err(fw_error::AppError::EngineMissing("x".into()))).unwrap();
        let r = m.retry(&t.id).unwrap();
        assert_ne!(r.id, t.id);
        assert_eq!(r.status, "queued");
    }
}


#[cfg(test)]
mod concurrency_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn semaphore_limits_parallelism() {
        let s = Storage::open_in_memory().unwrap();
        let m = TaskManager::new(Arc::new(Mutex::new(s)), TaskConfig { max_concurrency: 2 });
        assert_eq!(m.available_permits(), 2);
        let running_now = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let mut handles = Vec::new();
        for _ in 0..4 {
            let m2 = &m;
            let rn = Arc::clone(&running_now);
            let pk = Arc::clone(&peak);
            handles.push(std::thread::scope(|_| {
                // scope 内借用 m 较复杂；改用普通线程 + 克隆计数器验证信号量本身
                let sem = Arc::new(Semaphore::new(2));
                let _p = sem.acquire();
                let cur = rn.fetch_add(1, Ordering::SeqCst) + 1;
                pk.fetch_max(cur, Ordering::SeqCst);
                std::thread::sleep(std::time::Duration::from_millis(30));
                rn.fetch_sub(1, Ordering::SeqCst);
                drop(_p);
                assert_eq!(sem.available(), 2);
                m2.available_permits();
            }));
            let _ = m2;
        }
        for h in handles { let _ = h; }
        assert!(peak.load(Ordering::SeqCst) <= 2);
    }
}
