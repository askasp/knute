use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use dashmap::DashMap;

use crate::infra::rocks::keys::pad13;
use crate::infra::{DbError, DbResult, RocksDb, SharedDb, WriteBatch, CF_CKPT, CF_EVENTS};

use super::types::{EventEnvelope, EventMetadata, StreamKey};

/// Key prefix for the global event log: evt_all/{global_pos:013}
fn global_key(pos: u64) -> String {
    format!("evt_all/{}", pad13(pos))
}

/// Key prefix for stream events: evt/{kind}/{id}/{ver:013}
fn stream_key(stream: &StreamKey, version: u64) -> String {
    format!("evt/{}/{}/{}", stream.kind, stream.id, pad13(version))
}

/// Key for stream version counter: evt_ver/{kind}/{id}
fn stream_version_key(stream: &StreamKey) -> String {
    format!("evt_ver/{}/{}", stream.kind, stream.id)
}

/// Key for checkpoint storage: ckpt/proj/{name}
fn checkpoint_key(projector_name: &str) -> String {
    format!("ckpt/proj/{}", projector_name)
}

pub struct EventStore {
    db: SharedDb,
    /// In-memory counter for global position (loaded from DB on startup)
    global_position: AtomicU64,
    /// Per-stream locks to serialize writes to the same stream
    /// Different streams can be written concurrently
    stream_locks: DashMap<StreamKey, Arc<Mutex<()>>>,
}

impl EventStore {
    pub fn new(db: SharedDb) -> DbResult<Self> {
        // Find the highest global position by scanning evt_all/
        let max_pos = Self::find_max_global_position(&db)?;

        Ok(Self {
            db,
            global_position: AtomicU64::new(max_pos),
            stream_locks: DashMap::new(),
        })
    }

    fn find_max_global_position(db: &RocksDb) -> DbResult<u64> {
        let entries = db.prefix_scan_keys(CF_EVENTS, "evt_all/")?;
        if let Some(last_key) = entries.last() {
            // Parse position from key: evt_all/{pos:013}
            if let Some(pos_str) = last_key.strip_prefix("evt_all/") {
                if let Ok(pos) = pos_str.parse::<u64>() {
                    return Ok(pos);
                }
            }
        }
        Ok(0)
    }

    /// Append an event to a stream with optimistic concurrency control.
    ///
    /// If `expected_version` is Some, the append will fail if the current stream
    /// version doesn't match. Use None to append without version checking.
    ///
    /// Returns the global position of the appended event.
    ///
    /// This method uses per-stream locking to ensure serialized writes within
    /// a stream while allowing concurrent writes to different streams.
    pub fn append_event<T: serde::Serialize>(
        &self,
        stream: &StreamKey,
        event_type: &str,
        payload: &T,
        metadata: EventMetadata,
        expected_version: Option<u64>,
    ) -> DbResult<u64> {
        // Get or create lock for this stream
        let lock = self
            .stream_locks
            .entry(stream.clone())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone();

        // Acquire the lock for this stream - serializes all writes to this stream
        let _guard = lock.lock().unwrap();

        // Load current stream version from counter (O(1) instead of O(n))
        let version_key = stream_version_key(stream);
        let current_version = match self.db.get(CF_EVENTS, &version_key)? {
            Some(bytes) => {
                let s = String::from_utf8_lossy(&bytes);
                s.parse::<u64>().unwrap_or(0)
            }
            None => 0,
        };

        // Check expected version if provided
        if let Some(expected) = expected_version {
            if current_version != expected {
                return Err(DbError::Conflict(format!(
                    "Expected version {} but found {}",
                    expected, current_version
                )));
            }
        }

        // Allocate global position (atomic, thread-safe)
        let global_pos = self.global_position.fetch_add(1, Ordering::SeqCst) + 1;
        let stream_version = current_version;

        let envelope = EventEnvelope {
            global_position: global_pos,
            stream_version,
            stream_key: stream.clone(),
            event_type: event_type.to_string(),
            payload: serde_json::to_value(payload)?,
            metadata,
        };

        let mut batch = WriteBatch::new();

        // Write to global log: evt_all/{pos} -> "{kind}:{id}:{ver}"
        let global_value = format!("{}:{}:{}", stream.kind, stream.id, stream_version);
        batch.put(CF_EVENTS, &global_key(global_pos), global_value.into_bytes());

        // Write to stream: evt/{kind}/{id}/{ver} -> EventEnvelope JSON
        batch.put_json(CF_EVENTS, &stream_key(stream, stream_version), &envelope)?;

        // Update stream version counter
        let new_version = (current_version + 1).to_string();
        batch.put(CF_EVENTS, &version_key, new_version.into_bytes());

        self.db.write_batch(batch)?;

        Ok(global_pos)
    }

    /// Load all events for a specific stream, ordered by version.
    pub fn load_stream(&self, stream: &StreamKey) -> DbResult<Vec<EventEnvelope>> {
        let prefix = format!("evt/{}/{}/", stream.kind, stream.id);
        self.db.prefix_scan_json(CF_EVENTS, &prefix)
            .map(|entries| entries.into_iter().map(|(_, v)| v).collect())
    }

    /// Load events from the global log after a given position.
    /// Returns events with global_position > after_position.
    pub fn load_global_after(&self, after_position: u64, limit: usize) -> DbResult<Vec<EventEnvelope>> {
        let start_key = global_key(after_position + 1);
        let entries = self.db.range_scan(CF_EVENTS, &start_key, Some("evt_all/"))?;

        let mut events = Vec::new();
        for (_key, value) in entries.into_iter().take(limit) {
            // Parse the pointer: "{kind}:{id}:{ver}"
            let pointer = String::from_utf8_lossy(&value);
            let parts: Vec<&str> = pointer.split(':').collect();
            if parts.len() != 3 {
                continue;
            }

            let kind = parts[0];
            let id: uuid::Uuid = match parts[1].parse() {
                Ok(id) => id,
                Err(_) => continue,
            };
            let version: u64 = match parts[2].parse() {
                Ok(v) => v,
                Err(_) => continue,
            };

            let stream = StreamKey::new(kind, id);
            let event_key = stream_key(&stream, version);

            if let Some(envelope) = self.db.get_json::<EventEnvelope>(CF_EVENTS, &event_key)? {
                events.push(envelope);
            }
        }

        Ok(events)
    }

    /// Get the current global position (last written position).
    pub fn current_position(&self) -> u64 {
        self.global_position.load(Ordering::SeqCst)
    }

    /// Load a projector's checkpoint with version checking.
    ///
    /// Returns (version, position). If the stored version doesn't match
    /// expected_version, returns (0, 0) to trigger a rebuild.
    ///
    /// Checkpoint format: "{version}:{position}"
    pub fn load_checkpoint(&self, projector_name: &str, expected_version: u32) -> DbResult<(u32, u64)> {
        let key = checkpoint_key(projector_name);
        match self.db.get(CF_CKPT, &key)? {
            Some(bytes) => {
                let s = String::from_utf8_lossy(&bytes);
                // Parse "{version}:{position}" format
                if let Some((ver_str, pos_str)) = s.split_once(':') {
                    let stored_version: u32 = ver_str.parse().unwrap_or(0);
                    let position: u64 = pos_str.parse().unwrap_or(0);

                    if stored_version == expected_version {
                        Ok((stored_version, position))
                    } else {
                        // Version mismatch - trigger rebuild
                        tracing::info!(
                            "Projector '{}' version changed ({} -> {}), will rebuild",
                            projector_name,
                            stored_version,
                            expected_version
                        );
                        Ok((expected_version, 0))
                    }
                } else {
                    // Old format (just position) - treat as version 0, trigger rebuild
                    tracing::info!(
                        "Projector '{}' has old checkpoint format, will rebuild",
                        projector_name
                    );
                    Ok((expected_version, 0))
                }
            }
            None => Ok((expected_version, 0)), // No checkpoint, start from 0
        }
    }

    /// Save checkpoint as part of a batch (used by projection runner).
    ///
    /// Stores in format: "{version}:{position}"
    pub fn checkpoint_to_batch(
        batch: &mut WriteBatch,
        projector_name: &str,
        version: u32,
        position: u64,
    ) {
        let key = checkpoint_key(projector_name);
        let value = format!("{}:{}", version, position);
        batch.put(CF_CKPT, &key, value.into_bytes());
    }

    /// Get a reference to the underlying database.
    pub fn db(&self) -> &SharedDb {
        &self.db
    }
}

pub type SharedEventStore = Arc<EventStore>;
