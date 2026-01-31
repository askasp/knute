use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Queued,
    Running,
    Succeeded,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskRow {
    pub id: Uuid,
    pub task_type: String,
    pub queue: String,
    pub payload: serde_json::Value,
    pub status: TaskStatus,
    pub attempts: u32,
    pub max_attempts: u32,
    pub run_at_ms: i64,
    pub lease_until_ms: Option<i64>,
    pub error: Option<String>,
    pub created_at_ms: i64,
}

impl TaskRow {
    pub fn new<T: Serialize>(task_type: &str, queue: &str, payload: &T) -> Self {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;

        Self {
            id: Uuid::new_v4(),
            task_type: task_type.to_string(),
            queue: queue.to_string(),
            payload: serde_json::to_value(payload).unwrap_or(serde_json::Value::Null),
            status: TaskStatus::Queued,
            attempts: 0,
            max_attempts: 3,
            run_at_ms: now_ms,
            lease_until_ms: None,
            error: None,
            created_at_ms: now_ms,
        }
    }

    pub fn with_delay(mut self, delay_ms: i64) -> Self {
        self.run_at_ms += delay_ms;
        self
    }

    pub fn with_max_attempts(mut self, max_attempts: u32) -> Self {
        self.max_attempts = max_attempts;
        self
    }
}

#[derive(Debug, Clone)]
pub struct QueueConfig {
    pub name: String,
    pub concurrency: usize,
    pub poll_interval_ms: u64,
    pub lease_duration_ms: i64,
    pub base_retry_delay_ms: i64,
}

impl QueueConfig {
    pub fn new(name: impl Into<String>, concurrency: usize) -> Self {
        Self {
            name: name.into(),
            concurrency,
            poll_interval_ms: 500,
            lease_duration_ms: 5 * 60 * 1000, // 5 minutes
            base_retry_delay_ms: 5000,        // 5 seconds
        }
    }
}
