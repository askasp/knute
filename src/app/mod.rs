pub mod error;
pub mod http;
pub mod state;

pub use error::ApiError;
pub use http::{create_api_doc, node_routes};
pub use state::AppState;

use axum::http::HeaderMap;
use uuid::Uuid;

/// Extract actor ID from request headers.
pub fn extract_actor(headers: &HeaderMap) -> Result<Uuid, ApiError> {
    headers
        .get("x-user-id")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<Uuid>().ok())
        .ok_or_else(|| ApiError::BadRequest("Missing or invalid x-user-id header".to_string()))
}
