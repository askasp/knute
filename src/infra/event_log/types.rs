use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Identifies an event stream by kind and ID.
/// Example: StreamKey::new("post", post_id) for a post's event stream.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StreamKey {
    pub kind: String,
    pub id: Uuid,
}

impl StreamKey {
    pub fn new(kind: impl Into<String>, id: Uuid) -> Self {
        Self {
            kind: kind.into(),
            id,
        }
    }

    /// Format: {kind}/{id}
    pub fn as_string(&self) -> String {
        format!("{}/{}", self.kind, self.id)
    }
}

impl std::fmt::Display for StreamKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.kind, self.id)
    }
}

/// Metadata associated with an event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventMetadata {
    pub actor_id: Option<Uuid>,
    pub correlation_id: Option<Uuid>,
    pub timestamp_ms: i64,
}

impl EventMetadata {
    pub fn new() -> Self {
        Self {
            actor_id: None,
            correlation_id: None,
            timestamp_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as i64,
        }
    }

    pub fn with_actor(mut self, actor_id: Uuid) -> Self {
        self.actor_id = Some(actor_id);
        self
    }

    pub fn with_correlation(mut self, correlation_id: Uuid) -> Self {
        self.correlation_id = Some(correlation_id);
        self
    }
}

impl Default for EventMetadata {
    fn default() -> Self {
        Self::new()
    }
}

/// An event envelope containing the event data and metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventEnvelope {
    /// Global position across all streams (monotonically increasing)
    pub global_position: u64,
    /// Position within the specific stream (0-indexed)
    pub stream_version: u64,
    /// The stream this event belongs to
    pub stream_key: StreamKey,
    /// Event type name (e.g., "post_created", "comment_added")
    pub event_type: String,
    /// The event payload as JSON
    pub payload: serde_json::Value,
    /// Event metadata
    pub metadata: EventMetadata,
}

impl EventEnvelope {
    /// Deserialize the payload into a specific type.
    pub fn payload_as<T: serde::de::DeserializeOwned>(&self) -> Result<T, serde_json::Error> {
        serde_json::from_value(self.payload.clone())
    }
}
