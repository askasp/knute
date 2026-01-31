use std::collections::HashMap;
use std::time::Duration;

use tokio::time::sleep;

use crate::infra::event_log::{EventStore, SharedEventStore};
use crate::infra::WriteBatch;

use super::Projector;

const BATCH_SIZE: usize = 100;
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Run projections sequentially, processing events from the global log.
///
/// This function runs forever, polling for new events and applying them
/// to projectors that haven't seen them yet.
///
/// Each projector tracks its own checkpoint independently. When a projector's
/// version changes, only that projector rebuilds - others continue from their
/// current position.
pub async fn run_projections(
    event_store: SharedEventStore,
    projectors: Vec<Box<dyn Projector>>,
) {
    // Load checkpoint for each projector individually
    let mut checkpoints: HashMap<&str, u64> = HashMap::new();
    let mut min_position = u64::MAX;

    for projector in &projectors {
        let (_, pos) = match event_store.load_checkpoint(projector.name(), projector.version()) {
            Ok(result) => result,
            Err(e) => {
                tracing::warn!(
                    "Failed to load checkpoint for {}, starting from 0: {}",
                    projector.name(),
                    e
                );
                (projector.version(), 0)
            }
        };
        checkpoints.insert(projector.name(), pos);
        if pos < min_position {
            min_position = pos;
        }
    }

    if min_position == u64::MAX {
        min_position = 0;
    }

    tracing::info!(
        "Starting projection runner from position {} with {} projectors",
        min_position,
        projectors.len()
    );

    // Log individual projector positions
    for projector in &projectors {
        let pos = checkpoints.get(projector.name()).copied().unwrap_or(0);
        tracing::info!(
            "  {} v{} @ position {}",
            projector.name(),
            projector.version(),
            pos
        );
    }

    let mut last_position = min_position;

    loop {
        match event_store.load_global_after(last_position, BATCH_SIZE) {
            Ok(events) => {
                if events.is_empty() {
                    sleep(POLL_INTERVAL).await;
                    continue;
                }

                for event in events {
                    let mut batch = WriteBatch::new();
                    let mut any_projector_handled = false;

                    // Apply event only to projectors that haven't seen it
                    for projector in &projectors {
                        let projector_pos = checkpoints.get(projector.name()).copied().unwrap_or(0);

                        // Skip if this projector has already processed this event
                        if projector_pos >= event.global_position {
                            continue;
                        }

                        any_projector_handled = true;

                        if let Err(e) = projector.handle(&event, &mut batch) {
                            tracing::error!(
                                "Projector {} failed on event {}: {}",
                                projector.name(),
                                event.global_position,
                                e
                            );
                            panic!(
                                "Projection failure in {}: {}",
                                projector.name(),
                                e
                            );
                        }

                        // Update checkpoint for this projector
                        EventStore::checkpoint_to_batch(
                            &mut batch,
                            projector.name(),
                            projector.version(),
                            event.global_position,
                        );

                        // Update in-memory checkpoint
                        checkpoints.insert(projector.name(), event.global_position);
                    }

                    // Only write batch if any projector handled the event
                    if any_projector_handled && !batch.is_empty() {
                        if let Err(e) = event_store.db().write_batch(batch) {
                            tracing::error!(
                                "Failed to write projection batch at position {}: {}",
                                event.global_position,
                                e
                            );
                            panic!("Projection write failure: {}", e);
                        }

                        tracing::debug!(
                            "Processed event {} ({})",
                            event.global_position,
                            event.event_type
                        );
                    }

                    last_position = event.global_position;
                }
            }
            Err(e) => {
                tracing::error!("Failed to load events: {}", e);
                panic!("Failed to load events: {}", e);
            }
        }
    }
}
