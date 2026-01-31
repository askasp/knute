//! Protocol types for Unix socket communication.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::domains::node::NodeCommand;

/// Request sent from client to server over Unix socket.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SocketRequest {
    /// Execute a node command
    Command {
        actor_id: Uuid,
        command: NodeCommand,
    },
    /// Execute multiple node commands in a batch (for high throughput)
    BatchCommands {
        actor_id: Uuid,
        commands: Vec<NodeCommand>,
    },
    /// Execute a query
    Query { query: QueryRequest },
    /// Get server stats
    Stats,
    /// Get recent events
    Events { after: u64, limit: usize },
    /// Get telemetry metrics
    Metrics,
    /// List available read model types (e.g., ["node"])
    ListReadModelTypes,
    /// List all entities of a read model type as raw JSON
    ListReadModels { model_type: String },
    /// Get a single read model entity by type and ID
    GetReadModel { model_type: String, id: String },
}

/// Query request types.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum QueryRequest {
    /// Get a specific node by ID
    GetNode { get_node: String },
    /// List nodes by kind
    ListNodesByKind { list_nodes_by_kind: String },
    /// List nodes by owner
    ListNodesByOwner { list_nodes_by_owner: String },
    /// Search nodes
    SearchNodes { search_nodes: String, kind: Option<String> },
    /// Get outgoing links from a node
    GetOutgoingLinks { get_outgoing_links: String },
    /// Get backlinks to a node
    GetBacklinks { get_backlinks: String },
    /// List published blog posts
    ListPublishedPosts { list_published_posts: bool },
    /// List tasks by status
    ListTasksByStatus { list_tasks_by_status: String },
    /// List tasks by project
    ListTasksByProject { list_tasks_by_project: String },
    /// Simple query without parameters
    Simple(SimpleQuery),
}

/// Simple query without parameters.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SimpleQuery {
    ListNodes,
}

/// Response sent from server to client.
#[derive(Debug, Serialize)]
pub struct SocketResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl SocketResponse {
    pub fn ok(data: impl Serialize) -> Self {
        Self {
            ok: true,
            data: Some(serde_json::to_value(data).unwrap_or(Value::Null)),
            error: None,
        }
    }

    pub fn ok_empty() -> Self {
        Self {
            ok: true,
            data: None,
            error: None,
        }
    }

    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            data: None,
            error: Some(msg.into()),
        }
    }
}

/// Stats returned by the Stats request.
#[derive(Debug, Serialize, Deserialize)]
pub struct ServerStats {
    pub event_position: u64,
    pub node_count: usize,
}

/// Event data for Events request.
#[derive(Debug, Serialize, Deserialize)]
pub struct EventData {
    pub global_position: u64,
    pub stream_version: u64,
    pub stream_kind: String,
    pub stream_id: Uuid,
    pub event_type: String,
    pub timestamp_ms: i64,
}
