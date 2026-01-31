//! Unix socket server for dashboard communication.

pub mod protocol;
pub mod server;

pub use protocol::{EventData, QueryRequest, ServerStats, SocketRequest, SocketResponse};
pub use server::run_socket_server;

// Re-export MetricsSnapshot from metrics module
pub use crate::infra::metrics::MetricsSnapshot;
