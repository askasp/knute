//! HTTP handlers for the node domain.

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::routing::{get, post};
use axum::Json;
use axum::Router;
use serde::Deserialize;
use utoipa::{IntoParams, OpenApi};
use uuid::Uuid;

use crate::app::{extract_actor, ApiError, AppState};

use super::commands::{CommandResult, NodeCommand};
use super::queries;
use super::types::{NodeKind, Priority, ProjectStatus, TaskStatus};
use super::views::NodeView;

// ============================================================================
// Query Parameters
// ============================================================================

#[derive(Debug, Deserialize, IntoParams)]
pub struct ListNodesParams {
    /// Filter by node kind
    pub kind: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct SearchNodesParams {
    /// Search query
    pub q: String,
    /// Filter by node kind
    pub kind: Option<String>,
}

// ============================================================================
// Command Endpoint
// ============================================================================

/// Execute a node command
///
/// Single endpoint for all node write operations. The command type is
/// determined by the `type` field in the request body.
#[utoipa::path(
    post,
    path = "/nodes/commands",
    tag = "Node - Commands",
    request_body = NodeCommand,
    responses(
        (status = 200, description = "Command executed", body = CommandResult),
        (status = 400, description = "Bad request"),
        (status = 404, description = "Not found"),
        (status = 409, description = "Conflict"),
    ),
    params(
        ("x-user-id" = Uuid, Header, description = "Actor ID"),
    ),
)]
pub async fn execute_command(
    headers: HeaderMap,
    State(state): State<AppState>,
    Json(cmd): Json<NodeCommand>,
) -> Result<Json<CommandResult>, ApiError> {
    state.metrics.inc_http_request();
    state.metrics.inc_commands_executed();
    let actor_id = extract_actor(&headers)?;
    let result = cmd.execute(&state.event_store, actor_id)?;
    state.metrics.inc_events_appended();
    Ok(Json(result))
}

// ============================================================================
// Generic Query Endpoints
// ============================================================================

/// List all nodes
#[utoipa::path(
    get,
    path = "/nodes",
    tag = "Node - Queries",
    responses((status = 200, body = Vec<NodeView>)),
    params(ListNodesParams),
)]
pub async fn list_nodes(
    Query(params): Query<ListNodesParams>,
    State(state): State<AppState>,
) -> Result<Json<Vec<NodeView>>, ApiError> {
    state.metrics.inc_http_request();
    state.metrics.inc_queries_executed();

    let nodes = if let Some(kind) = params.kind {
        queries::list_nodes_by_kind(&state.db, &kind)?
    } else {
        queries::list_nodes(&state.db)?
    };

    Ok(Json(nodes))
}

/// Get a node by ID
#[utoipa::path(
    get,
    path = "/nodes/{id}",
    tag = "Node - Queries",
    responses(
        (status = 200, body = NodeView),
        (status = 404, description = "Not found"),
    ),
    params(("id" = Uuid, Path, description = "Node ID")),
)]
pub async fn get_node(
    Path(id): Path<Uuid>,
    State(state): State<AppState>,
) -> Result<Json<NodeView>, ApiError> {
    state.metrics.inc_http_request();
    state.metrics.inc_queries_executed();
    Ok(Json(queries::get_node(&state.db, id)?))
}

/// Search nodes
#[utoipa::path(
    get,
    path = "/nodes/search",
    tag = "Node - Queries",
    responses((status = 200, body = Vec<NodeView>)),
    params(SearchNodesParams),
)]
pub async fn search_nodes(
    Query(params): Query<SearchNodesParams>,
    State(state): State<AppState>,
) -> Result<Json<Vec<NodeView>>, ApiError> {
    state.metrics.inc_http_request();
    state.metrics.inc_queries_executed();
    Ok(Json(queries::search_nodes(
        &state.db,
        &params.q,
        params.kind.as_deref(),
    )?))
}

/// Get outgoing links from a node
#[utoipa::path(
    get,
    path = "/nodes/{id}/links",
    tag = "Node - Graph",
    responses((status = 200, body = Vec<Uuid>)),
    params(("id" = Uuid, Path, description = "Node ID")),
)]
pub async fn get_outgoing_links(
    Path(id): Path<Uuid>,
    State(state): State<AppState>,
) -> Result<Json<Vec<Uuid>>, ApiError> {
    state.metrics.inc_http_request();
    state.metrics.inc_queries_executed();
    Ok(Json(queries::get_outgoing_links(&state.db, id)?))
}

/// Get backlinks to a node
#[utoipa::path(
    get,
    path = "/nodes/{id}/backlinks",
    tag = "Node - Graph",
    responses((status = 200, body = Vec<Uuid>)),
    params(("id" = Uuid, Path, description = "Node ID")),
)]
pub async fn get_backlinks(
    Path(id): Path<Uuid>,
    State(state): State<AppState>,
) -> Result<Json<Vec<Uuid>>, ApiError> {
    state.metrics.inc_http_request();
    state.metrics.inc_queries_executed();
    Ok(Json(queries::get_backlinks(&state.db, id)?))
}

/// List published blog posts
#[utoipa::path(
    get,
    path = "/nodes/published",
    tag = "Node - Queries",
    responses((status = 200, body = Vec<NodeView>)),
)]
pub async fn list_published_posts(
    State(state): State<AppState>,
) -> Result<Json<Vec<NodeView>>, ApiError> {
    state.metrics.inc_http_request();
    state.metrics.inc_queries_executed();
    Ok(Json(queries::list_published_posts(&state.db)?))
}

// ============================================================================
// Router
// ============================================================================

/// Node domain routes.
pub fn node_routes() -> Router<AppState> {
    Router::new()
        // Command endpoint
        .route("/nodes/commands", post(execute_command))
        // Query endpoints
        .route("/nodes", get(list_nodes))
        .route("/nodes/search", get(search_nodes))
        .route("/nodes/published", get(list_published_posts))
        .route("/nodes/:id", get(get_node))
        .route("/nodes/:id/links", get(get_outgoing_links))
        .route("/nodes/:id/backlinks", get(get_backlinks))
}

// ============================================================================
// OpenAPI
// ============================================================================

#[derive(OpenApi)]
#[openapi(
    paths(
        execute_command,
        list_nodes,
        get_node,
        search_nodes,
        get_outgoing_links,
        get_backlinks,
        list_published_posts,
    ),
    components(schemas(
        NodeCommand,
        CommandResult,
        NodeView,
        NodeKind,
        TaskStatus,
        Priority,
        ProjectStatus,
    )),
    tags(
        (name = "Node - Commands", description = "Write operations via command envelope"),
        (name = "Node - Queries", description = "Read operations from projections"),
        (name = "Node - Graph", description = "Link graph operations"),
    )
)]
pub struct NodeApiDoc;
