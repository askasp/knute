use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::Semaphore;
use tokio::time::interval;

use super::store::SharedTaskStore;
use super::types::{QueueConfig, TaskRow};

/// Error type for task handlers.
#[derive(Debug, thiserror::Error)]
pub enum TaskError {
    #[error("Task failed: {0}")]
    Failed(String),
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

/// Trait for task handlers.
#[async_trait]
pub trait TaskHandler: Send + Sync {
    /// The task type this handler processes.
    fn task_type(&self) -> &'static str;

    /// Handle a task. Return Ok(()) on success, Err on failure.
    async fn handle(&self, task: &TaskRow) -> Result<(), TaskError>;
}

/// A registry of task handlers.
pub struct TaskHandlers {
    handlers: HashMap<String, Arc<dyn TaskHandler>>,
}

impl TaskHandlers {
    pub fn new() -> Self {
        Self {
            handlers: HashMap::new(),
        }
    }

    pub fn register<H: TaskHandler + 'static>(mut self, handler: H) -> Self {
        self.handlers
            .insert(handler.task_type().to_string(), Arc::new(handler));
        self
    }

    pub fn get(&self, task_type: &str) -> Option<Arc<dyn TaskHandler>> {
        self.handlers.get(task_type).cloned()
    }
}

impl Default for TaskHandlers {
    fn default() -> Self {
        Self::new()
    }
}

/// Run a task executor for a specific queue.
pub async fn run_task_executor(
    config: QueueConfig,
    task_store: SharedTaskStore,
    handlers: Arc<TaskHandlers>,
) {
    let semaphore = Arc::new(Semaphore::new(config.concurrency));
    let mut ticker = interval(Duration::from_millis(config.poll_interval_ms));

    tracing::info!(
        "Starting task executor for queue '{}' with concurrency {}",
        config.name,
        config.concurrency
    );

    loop {
        ticker.tick().await;

        // Check if we have capacity
        let permit = match semaphore.clone().try_acquire_owned() {
            Ok(p) => p,
            Err(_) => continue, // At capacity, wait for next tick
        };

        // Scan for due tasks
        let tasks = match task_store.scan_due(&config.name, 1) {
            Ok(t) => t,
            Err(e) => {
                tracing::error!("Failed to scan tasks for queue '{}': {}", config.name, e);
                drop(permit);
                continue;
            }
        };

        if tasks.is_empty() {
            drop(permit);
            continue;
        }

        let mut task = tasks.into_iter().next().unwrap();

        // Try to claim the task
        match task_store.claim(&mut task, config.lease_duration_ms) {
            Ok(true) => {
                tracing::info!(
                    "Claimed task {} ({}) from queue '{}', attempt {}",
                    task.id,
                    task.task_type,
                    config.name,
                    task.attempts
                );
            }
            Ok(false) => {
                // Task was claimed by another executor
                drop(permit);
                continue;
            }
            Err(e) => {
                tracing::error!("Failed to claim task {}: {}", task.id, e);
                drop(permit);
                continue;
            }
        }

        // Execute the task
        let task_store = task_store.clone();
        let handlers = handlers.clone();
        let base_retry_delay_ms = config.base_retry_delay_ms;

        tokio::spawn(async move {
            let _permit = permit; // Hold permit until task completes

            let result = match handlers.get(&task.task_type) {
                Some(handler) => handler.handle(&task).await,
                None => Err(TaskError::Failed(format!(
                    "No handler for task type: {}",
                    task.task_type
                ))),
            };

            match result {
                Ok(()) => {
                    if let Err(e) = task_store.complete(&task) {
                        tracing::error!("Failed to mark task {} as complete: {}", task.id, e);
                    } else {
                        tracing::info!("Task {} ({}) completed successfully", task.id, task.task_type);
                    }
                }
                Err(e) => {
                    let error_msg = e.to_string();
                    if let Err(db_err) = task_store.fail(&task, &error_msg, base_retry_delay_ms) {
                        tracing::error!("Failed to mark task {} as failed: {}", task.id, db_err);
                    } else if task.attempts < task.max_attempts {
                        tracing::warn!(
                            "Task {} ({}) failed, will retry: {}",
                            task.id,
                            task.task_type,
                            error_msg
                        );
                    } else {
                        tracing::error!(
                            "Task {} ({}) failed permanently after {} attempts: {}",
                            task.id,
                            task.task_type,
                            task.attempts,
                            error_msg
                        );
                    }
                }
            }
        });
    }
}
