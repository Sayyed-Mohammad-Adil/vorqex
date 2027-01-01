//! Bounded background task manager with concurrency limits and status tracking.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use tokio::sync::{RwLock, Semaphore};

use crate::engine::events::{EventBus, PlatformEvent};
use crate::error::{Result, VorqexError};

/// Execution status of a managed background task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    /// Waiting for a concurrency permit.
    Queued,
    /// Currently executing.
    Running,
    /// Completed successfully.
    Succeeded,
    /// Terminated with an error message.
    Failed(String),
}

/// Metadata record for a submitted background task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskRecord {
    /// Unique task identifier.
    pub id: String,
    /// Human-readable task name.
    pub name: String,
    /// Current status.
    pub status: TaskStatus,
}

/// Bounded asynchronous task manager backed by a [`Semaphore`].
pub struct TaskManager {
    semaphore: Arc<Semaphore>,
    max_concurrent: usize,
    next_id: AtomicU64,
    records: Arc<RwLock<BTreeMap<String, TaskRecord>>>,
    events: EventBus,
}

impl TaskManager {
    /// Creates a new [`TaskManager`] allowing at most `max_concurrent` parallel tasks.
    #[must_use]
    pub fn new(max_concurrent: usize, events: EventBus) -> Self {
        let cap = max_concurrent.max(1);
        Self {
            semaphore: Arc::new(Semaphore::new(cap)),
            max_concurrent: cap,
            next_id: AtomicU64::new(1),
            records: Arc::new(RwLock::new(BTreeMap::new())),
            events,
        }
    }

    /// Returns the configured maximum concurrent tasks.
    #[must_use]
    pub const fn max_concurrent(&self) -> usize {
        self.max_concurrent
    }

    /// Submits an async task for bounded execution and returns its task ID and join handle.
    pub async fn spawn<F>(
        &self,
        name: impl Into<String>,
        fut: F,
    ) -> Result<(String, tokio::task::JoinHandle<Result<()>>)>
    where
        F: Future<Output = Result<()>> + Send + 'static,
    {
        let name = name.into();
        let id = format!("task-{}", self.next_id.fetch_add(1, Ordering::Relaxed));

        self.records.write().await.insert(
            id.clone(),
            TaskRecord {
                id: id.clone(),
                name: name.clone(),
                status: TaskStatus::Queued,
            },
        );
        self.events.publish(
            "tasks",
            PlatformEvent::TaskSubmitted {
                task_id: id.clone(),
                name,
            },
        );

        let sem = Arc::clone(&self.semaphore);
        let records = Arc::clone(&self.records);
        let events = self.events.clone();
        let task_id = id.clone();

        let handle = tokio::spawn(async move {
            let _permit = sem.acquire_owned().await.map_err(|_| VorqexError::Task {
                task_id: task_id.clone(),
                reason: "task semaphore closed".to_owned(),
            })?;

            if let Some(rec) = records.write().await.get_mut(&task_id) {
                rec.status = TaskStatus::Running;
            }

            match fut.await {
                Ok(()) => {
                    if let Some(rec) = records.write().await.get_mut(&task_id) {
                        rec.status = TaskStatus::Succeeded;
                    }
                    events.publish(
                        "tasks",
                        PlatformEvent::TaskCompleted {
                            task_id: task_id.clone(),
                        },
                    );
                    Ok(())
                }
                Err(err) => {
                    let msg = err.to_string();
                    if let Some(rec) = records.write().await.get_mut(&task_id) {
                        rec.status = TaskStatus::Failed(msg.clone());
                    }
                    events.publish(
                        "tasks",
                        PlatformEvent::TaskFailed {
                            task_id: task_id.clone(),
                            error: msg,
                        },
                    );
                    Err(err)
                }
            }
        });

        Ok((id, handle))
    }

    /// Queries the current [`TaskRecord`] for a task ID.
    pub async fn get(&self, task_id: &str) -> Option<TaskRecord> {
        self.records.read().await.get(task_id).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn executes_bounded_task_and_tracks_completion() {
        let bus = EventBus::new(16);
        let mgr = TaskManager::new(2, bus);

        let (id, handle) = mgr
            .spawn("health-probe", async { Ok(()) })
            .await
            .expect("spawn");
        handle.await.expect("join").expect("task ok");

        let rec = mgr.get(&id).await.expect("record exists");
        assert_eq!(rec.status, TaskStatus::Succeeded);
    }
}
