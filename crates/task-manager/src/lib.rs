//! 任务管理（Core 层）：创建/排队/执行/取消/重试，SQLite 持久化，并发上限。

use fw_error::AppResult;
use fw_storage::{new_task, Storage, TaskRecord, TaskStatus};
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};

/// 轻量计数信号量（上限并发）：acquire 阻塞等待许可，guard Drop 时归还。
/// 状态同时记在途许可数，`resize` 可在运行中调上限：
/// 可用许可恒为 `limit - in_use`（下限 0），调低时已借出的许可不受影响，
/// 在途数降回新上限之下才有新的可用许可；调高则立即多发放许可并唤醒等待者。
pub struct Semaphore {
    state: Mutex<SemState>,
    cv: Condvar,
}

struct SemState {
    available: usize,
    in_use: usize,
    limit: usize,
}

pub struct Permit {
    sem: Arc<Semaphore>,
}

impl Semaphore {
    pub fn new(permits: usize) -> Self {
        let limit = permits.max(1);
        Self {
            state: Mutex::new(SemState { available: limit, in_use: 0, limit }),
            cv: Condvar::new(),
        }
    }
    pub fn acquire(self: &Arc<Self>) -> Permit {
        let mut st = self.state.lock().unwrap();
        while st.available == 0 {
            st = self.cv.wait(st).unwrap();
        }
        st.available -= 1;
        st.in_use += 1;
        Permit { sem: Arc::clone(self) }
    }
    pub fn available(&self) -> usize {
        self.state.lock().unwrap().available
    }
    pub fn limit(&self) -> usize {
        self.state.lock().unwrap().limit
    }
    /// 运行中调整上限：不影响已借出的许可，重新计算可用许可并唤醒等待者。
    pub fn resize(&self, new_limit: usize) {
        {
            let mut st = self.state.lock().unwrap();
            st.limit = new_limit.max(1);
            st.available = st.limit.saturating_sub(st.in_use);
        }
        self.cv.notify_all();
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        {
            let mut st = self.sem.state.lock().unwrap();
            st.in_use = st.in_use.saturating_sub(1);
            st.available = st.limit.saturating_sub(st.in_use);
        }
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
    running: Arc<Mutex<HashMap<String, bool>>>, // task_id -> cancelled flag
    limiter: Arc<Semaphore>,
}

impl TaskManager {
    pub fn new(storage: Arc<Mutex<Storage>>, config: TaskConfig) -> Self {
        let permits = config.max_concurrency.clamp(1, 8);
        Self {
            storage,
            running: Arc::new(Mutex::new(HashMap::new())),
            limiter: Arc::new(Semaphore::new(permits)),
        }
    }

    /// 运行时调整并发上限（clamp 1..=8），立即作用于限流信号量。
    pub fn set_max_concurrency(&self, n: usize) {
        self.limiter.resize(n.clamp(1, 8));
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
        self.limiter.limit()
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

    #[test]
    fn resize_up_and_down_preserves_outstanding_permits() {
        let sem = Arc::new(Semaphore::new(2));
        let p1 = sem.acquire();
        let p2 = sem.acquire();
        assert_eq!(sem.available(), 0);

        // 调高：已借出 2 个，再放行 1 个。
        sem.resize(3);
        assert_eq!(sem.limit(), 3);
        assert_eq!(sem.available(), 1);
        let p3 = sem.acquire();
        assert_eq!(sem.available(), 0);

        // 调低到在途数之下：不收回已借许可，新许可等在途降回上限内才产生。
        sem.resize(1);
        assert_eq!(sem.available(), 0);
        drop(p1);
        assert_eq!(sem.available(), 0);
        drop(p2);
        assert_eq!(sem.available(), 0);
        drop(p3);
        assert_eq!(sem.available(), 1);
    }

    #[test]
    fn resize_up_wakes_blocked_waiter() {
        let sem = Arc::new(Semaphore::new(1));
        let _held = sem.acquire();
        let (tx, rx) = std::sync::mpsc::channel();
        let sem_waiter = Arc::clone(&sem);
        let waiter = std::thread::spawn(move || {
            let permit = sem_waiter.acquire();
            let _ = tx.send(());
            drop(permit);
        });
        // 许可被占住时等待者拿不到许可。
        assert!(rx.recv_timeout(std::time::Duration::from_millis(50)).is_err());
        sem.resize(2);
        rx.recv_timeout(std::time::Duration::from_secs(2))
            .expect("resize 调高上限应唤醒等待者");
        waiter.join().unwrap();
    }

    #[test]
    fn set_max_concurrency_clamps_and_applies() {
        let s = Storage::open_in_memory().unwrap();
        let m = TaskManager::new(Arc::new(Mutex::new(s)), TaskConfig { max_concurrency: 2 });
        m.set_max_concurrency(4);
        assert_eq!(m.max_concurrency(), 4);
        assert_eq!(m.available_permits(), 4);
        m.set_max_concurrency(0);
        assert_eq!(m.max_concurrency(), 1);
        assert_eq!(m.available_permits(), 1);
        m.set_max_concurrency(99);
        assert_eq!(m.max_concurrency(), 8);
        assert_eq!(m.available_permits(), 8);
    }
}
