use std::sync::Arc;

use crate::infra::rocks::keys::pad20;
use crate::infra::{DbResult, SharedDb, WriteBatch, CF_TASKS};

use super::types::{TaskRow, TaskStatus};

/// Key for task storage: task/{id}
fn task_key(id: &uuid::Uuid) -> String {
    format!("task/{}", id)
}

/// Key for task queue index: taskq/{queue}/{run_at:020}/{id}
fn queue_key(queue: &str, run_at_ms: i64, id: &uuid::Uuid) -> String {
    format!("taskq/{}/{}/{}", queue, pad20(run_at_ms), id)
}

pub struct TaskStore {
    db: SharedDb,
}

impl TaskStore {
    pub fn new(db: SharedDb) -> Self {
        Self { db }
    }

    /// Enqueue a task for processing.
    pub fn enqueue(&self, task: &TaskRow) -> DbResult<()> {
        let mut batch = WriteBatch::new();
        Self::enqueue_to_batch(&mut batch, task)?;
        self.db.write_batch(batch)
    }

    /// Enqueue a task as part of a batch (used by task producers).
    pub fn enqueue_to_batch(batch: &mut WriteBatch, task: &TaskRow) -> Result<(), serde_json::Error> {
        batch.put_json(CF_TASKS, &task_key(&task.id), task)?;
        batch.put(
            CF_TASKS,
            &queue_key(&task.queue, task.run_at_ms, &task.id),
            Vec::new(),
        );
        Ok(())
    }

    /// Scan for tasks that are due to run.
    pub fn scan_due(&self, queue: &str, limit: usize) -> DbResult<Vec<TaskRow>> {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;

        let prefix = format!("taskq/{}/", queue);
        let keys = self.db.prefix_scan_keys(CF_TASKS, &prefix)?;

        let mut tasks = Vec::new();
        for key in keys {
            if tasks.len() >= limit {
                break;
            }

            // Parse run_at from key: taskq/{queue}/{run_at:020}/{id}
            let parts: Vec<&str> = key.split('/').collect();
            if parts.len() != 4 {
                continue;
            }

            let run_at_ms: i64 = match parts[2].parse() {
                Ok(ms) => ms,
                Err(_) => continue,
            };

            // Stop if we've reached tasks not yet due
            if run_at_ms > now_ms {
                break;
            }

            let task_id: uuid::Uuid = match parts[3].parse() {
                Ok(id) => id,
                Err(_) => continue,
            };

            if let Some(task) = self.db.get_json::<TaskRow>(CF_TASKS, &task_key(&task_id))? {
                if task.status == TaskStatus::Queued {
                    tasks.push(task);
                }
            }
        }

        Ok(tasks)
    }

    /// Claim a task for processing (set status to Running with a lease).
    pub fn claim(&self, task: &mut TaskRow, lease_duration_ms: i64) -> DbResult<bool> {
        let key = task_key(&task.id);

        // Re-fetch to check current status
        let current = match self.db.get_json::<TaskRow>(CF_TASKS, &key)? {
            Some(t) => t,
            None => return Ok(false),
        };

        if current.status != TaskStatus::Queued {
            return Ok(false);
        }

        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;

        task.status = TaskStatus::Running;
        task.attempts += 1;
        task.lease_until_ms = Some(now_ms + lease_duration_ms);

        let mut batch = WriteBatch::new();
        batch.put_json(CF_TASKS, &key, task)?;
        // Remove from queue
        batch.delete(CF_TASKS, &queue_key(&task.queue, task.run_at_ms, &task.id));

        self.db.write_batch(batch)?;
        Ok(true)
    }

    /// Mark a task as completed successfully.
    pub fn complete(&self, task: &TaskRow) -> DbResult<()> {
        let mut updated = task.clone();
        updated.status = TaskStatus::Succeeded;
        updated.lease_until_ms = None;

        self.db.put_json(CF_TASKS, &task_key(&task.id), &updated)
    }

    /// Mark a task as failed, optionally rescheduling for retry.
    pub fn fail(&self, task: &TaskRow, error: &str, base_retry_delay_ms: i64) -> DbResult<()> {
        let mut updated = task.clone();
        updated.error = Some(error.to_string());

        if updated.attempts < updated.max_attempts {
            // Reschedule with exponential backoff
            let delay_ms = (updated.attempts as i64).pow(2) * base_retry_delay_ms;
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as i64;

            updated.status = TaskStatus::Queued;
            updated.run_at_ms = now_ms + delay_ms;
            updated.lease_until_ms = None;

            let mut batch = WriteBatch::new();
            batch.put_json(CF_TASKS, &task_key(&task.id), &updated)?;
            batch.put(
                CF_TASKS,
                &queue_key(&updated.queue, updated.run_at_ms, &updated.id),
                Vec::new(),
            );

            self.db.write_batch(batch)
        } else {
            // Max attempts reached - permanently failed
            updated.status = TaskStatus::Failed;
            updated.lease_until_ms = None;

            self.db.put_json(CF_TASKS, &task_key(&task.id), &updated)
        }
    }

    /// Get a reference to the underlying database.
    pub fn db(&self) -> &SharedDb {
        &self.db
    }
}

pub type SharedTaskStore = Arc<TaskStore>;
