//! Unix socket server for dashboard communication.

use std::collections::HashSet;
use std::path::Path;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;

use crate::app::AppState;
use crate::domains::node::{
    get_backlinks, get_node, get_outgoing_links, list_nodes, list_nodes_by_kind,
    list_nodes_by_owner, list_published_posts, list_tasks_by_project, list_tasks_by_status,
    search_nodes, NodeCommand, NodeView, TaskStatus,
};
use crate::infra::CF_RM;

use super::protocol::{
    EventData, QueryRequest, ServerStats, SimpleQuery, SocketRequest, SocketResponse,
};

/// Run the Unix socket server.
///
/// Listens on the given socket path and handles JSON-line requests.
pub async fn run_socket_server(socket_path: impl AsRef<Path>, state: AppState) {
    let socket_path = socket_path.as_ref();

    // Remove existing socket file if present
    if socket_path.exists() {
        let _ = std::fs::remove_file(socket_path);
    }

    let listener = match UnixListener::bind(socket_path) {
        Ok(l) => l,
        Err(e) => {
            tracing::error!("Failed to bind Unix socket at {:?}: {}", socket_path, e);
            return;
        }
    };

    tracing::info!("Socket server listening on {:?}", socket_path);

    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let state = state.clone();
                tokio::spawn(async move {
                    handle_connection(stream, state).await;
                });
            }
            Err(e) => {
                tracing::error!("Failed to accept socket connection: {}", e);
            }
        }
    }
}

async fn handle_connection(stream: tokio::net::UnixStream, state: AppState) {
    let (reader, mut writer) = stream.into_split();
    let mut reader = BufReader::new(reader);
    let mut line = String::new();

    loop {
        line.clear();
        match reader.read_line(&mut line).await {
            Ok(0) => break, // EOF
            Ok(_) => {
                // Track socket request
                state.metrics.inc_socket_request();

                let response = handle_request(&line, &state);
                let mut response_json = serde_json::to_string(&response).unwrap_or_else(|_| {
                    r#"{"ok":false,"error":"Failed to serialize response"}"#.to_string()
                });
                response_json.push('\n');

                if writer.write_all(response_json.as_bytes()).await.is_err() {
                    break;
                }
                if writer.flush().await.is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
}

fn handle_request(line: &str, state: &AppState) -> SocketResponse {
    let request: SocketRequest = match serde_json::from_str(line.trim()) {
        Ok(r) => r,
        Err(e) => return SocketResponse::err(format!("Invalid request: {}", e)),
    };

    match request {
        SocketRequest::Command { actor_id, command } => handle_command(actor_id, command, state),
        SocketRequest::BatchCommands { actor_id, commands } => {
            handle_batch_commands(actor_id, commands, state)
        }
        SocketRequest::Query { query } => handle_query(query, state),
        SocketRequest::Stats => handle_stats(state),
        SocketRequest::Events { after, limit } => handle_events(after, limit, state),
        SocketRequest::Metrics => handle_metrics(state),
        SocketRequest::ListReadModelTypes => handle_list_read_model_types(state),
        SocketRequest::ListReadModels { model_type } => handle_list_read_models(&model_type, state),
        SocketRequest::GetReadModel { model_type, id } => {
            handle_get_read_model(&model_type, &id, state)
        }
    }
}

fn handle_command(actor_id: uuid::Uuid, command: NodeCommand, state: &AppState) -> SocketResponse {
    state.metrics.inc_commands_executed();

    match command.execute(&state.event_store, actor_id) {
        Ok(result) => {
            state.metrics.inc_events_appended();
            SocketResponse::ok(result)
        }
        Err(e) => SocketResponse::err(e.to_string()),
    }
}

fn handle_batch_commands(
    actor_id: uuid::Uuid,
    commands: Vec<NodeCommand>,
    state: &AppState,
) -> SocketResponse {
    let mut success_count = 0;
    let mut error_count = 0;

    for command in commands {
        state.metrics.inc_commands_executed();
        match command.execute(&state.event_store, actor_id) {
            Ok(_) => {
                state.metrics.inc_events_appended();
                success_count += 1;
            }
            Err(_) => {
                error_count += 1;
            }
        }
    }

    SocketResponse::ok(serde_json::json!({
        "success": success_count,
        "errors": error_count
    }))
}

fn handle_query(query: QueryRequest, state: &AppState) -> SocketResponse {
    state.metrics.inc_queries_executed();

    match query {
        QueryRequest::Simple(SimpleQuery::ListNodes) => match list_nodes(&state.db) {
            Ok(nodes) => SocketResponse::ok(nodes),
            Err(e) => SocketResponse::err(e.to_string()),
        },
        QueryRequest::GetNode { get_node: id_str } => {
            let id = match id_str.parse::<uuid::Uuid>() {
                Ok(id) => id,
                Err(_) => return SocketResponse::err(format!("Invalid UUID: {}", id_str)),
            };
            match get_node(&state.db, id) {
                Ok(node) => SocketResponse::ok(node),
                Err(e) => SocketResponse::err(e.to_string()),
            }
        }
        QueryRequest::ListNodesByKind {
            list_nodes_by_kind: kind,
        } => match list_nodes_by_kind(&state.db, &kind) {
            Ok(nodes) => SocketResponse::ok(nodes),
            Err(e) => SocketResponse::err(e.to_string()),
        },
        QueryRequest::ListNodesByOwner {
            list_nodes_by_owner: owner_str,
        } => {
            let owner_id = match owner_str.parse::<uuid::Uuid>() {
                Ok(id) => id,
                Err(_) => {
                    return SocketResponse::err(format!(
                        "Invalid UUID: {}. Use full UUID format.",
                        owner_str
                    ))
                }
            };
            match list_nodes_by_owner(&state.db, owner_id) {
                Ok(nodes) => SocketResponse::ok(nodes),
                Err(e) => SocketResponse::err(e.to_string()),
            }
        }
        QueryRequest::SearchNodes {
            search_nodes: query,
            kind,
        } => match search_nodes(&state.db, &query, kind.as_deref()) {
            Ok(nodes) => SocketResponse::ok(nodes),
            Err(e) => SocketResponse::err(e.to_string()),
        },
        QueryRequest::GetOutgoingLinks {
            get_outgoing_links: id_str,
        } => {
            let id = match id_str.parse::<uuid::Uuid>() {
                Ok(id) => id,
                Err(_) => return SocketResponse::err(format!("Invalid UUID: {}", id_str)),
            };
            match get_outgoing_links(&state.db, id) {
                Ok(links) => SocketResponse::ok(links),
                Err(e) => SocketResponse::err(e.to_string()),
            }
        }
        QueryRequest::GetBacklinks {
            get_backlinks: id_str,
        } => {
            let id = match id_str.parse::<uuid::Uuid>() {
                Ok(id) => id,
                Err(_) => return SocketResponse::err(format!("Invalid UUID: {}", id_str)),
            };
            match get_backlinks(&state.db, id) {
                Ok(links) => SocketResponse::ok(links),
                Err(e) => SocketResponse::err(e.to_string()),
            }
        }
        QueryRequest::ListPublishedPosts { .. } => match list_published_posts(&state.db) {
            Ok(posts) => SocketResponse::ok(posts),
            Err(e) => SocketResponse::err(e.to_string()),
        },
        QueryRequest::ListTasksByStatus {
            list_tasks_by_status: status_str,
        } => {
            let status = match status_str.as_str() {
                "todo" => TaskStatus::Todo,
                "in_progress" => TaskStatus::InProgress,
                "done" => TaskStatus::Done,
                "cancelled" => TaskStatus::Cancelled,
                _ => return SocketResponse::err(format!("Invalid task status: {}", status_str)),
            };
            match list_tasks_by_status(&state.db, status) {
                Ok(tasks) => SocketResponse::ok(tasks),
                Err(e) => SocketResponse::err(e.to_string()),
            }
        }
        QueryRequest::ListTasksByProject {
            list_tasks_by_project: project_str,
        } => {
            let project_id = match project_str.parse::<uuid::Uuid>() {
                Ok(id) => id,
                Err(_) => return SocketResponse::err(format!("Invalid UUID: {}", project_str)),
            };
            match list_tasks_by_project(&state.db, project_id) {
                Ok(tasks) => SocketResponse::ok(tasks),
                Err(e) => SocketResponse::err(e.to_string()),
            }
        }
    }
}

fn handle_stats(state: &AppState) -> SocketResponse {
    let event_position = state.event_store.current_position();

    // Count nodes
    let node_count = state
        .db
        .prefix_scan_json::<NodeView>(crate::infra::CF_RM, "rm/node/")
        .map(|items| items.into_iter().filter(|(_, n)| !n.deleted).count())
        .unwrap_or(0);

    SocketResponse::ok(ServerStats {
        event_position,
        node_count,
    })
}

fn handle_events(after: u64, limit: usize, state: &AppState) -> SocketResponse {
    match state.event_store.load_global_after(after, limit) {
        Ok(events) => {
            let event_data: Vec<EventData> = events
                .into_iter()
                .map(|e| EventData {
                    global_position: e.global_position,
                    stream_version: e.stream_version,
                    stream_kind: e.stream_key.kind.clone(),
                    stream_id: e.stream_key.id,
                    event_type: e.event_type.clone(),
                    timestamp_ms: e.metadata.timestamp_ms,
                })
                .collect();
            SocketResponse::ok(event_data)
        }
        Err(e) => SocketResponse::err(e.to_string()),
    }
}

fn handle_metrics(state: &AppState) -> SocketResponse {
    let current_position = state.event_store.current_position();
    let snapshot = state.metrics.snapshot(current_position);
    SocketResponse::ok(snapshot)
}

/// List all read model types by scanning rm/ prefix and extracting unique type names.
fn handle_list_read_model_types(state: &AppState) -> SocketResponse {
    // Scan all keys under rm/ and extract the type (second component)
    // Keys are like: rm/node/{id}
    match state.db.prefix_scan_keys(CF_RM, "rm/") {
        Ok(keys) => {
            let mut types: HashSet<String> = HashSet::new();
            for key in keys {
                // Parse rm/{type}/{id}
                let parts: Vec<&str> = key.split('/').collect();
                if parts.len() >= 2 {
                    types.insert(parts[1].to_string());
                }
            }
            let mut type_list: Vec<String> = types.into_iter().collect();
            type_list.sort();
            SocketResponse::ok(type_list)
        }
        Err(e) => SocketResponse::err(e.to_string()),
    }
}

/// List all entities of a given read model type as raw JSON.
fn handle_list_read_models(model_type: &str, state: &AppState) -> SocketResponse {
    let prefix = format!("rm/{}/", model_type);
    match state.db.prefix_scan(CF_RM, &prefix) {
        Ok(entries) => {
            let mut items: Vec<serde_json::Value> = Vec::new();
            for (_key, value) in entries {
                if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&value) {
                    // Skip deleted items
                    if json.get("deleted").and_then(|v| v.as_bool()).unwrap_or(false) {
                        continue;
                    }
                    items.push(json);
                }
            }
            SocketResponse::ok(items)
        }
        Err(e) => SocketResponse::err(e.to_string()),
    }
}

/// Get a single read model entity by type and ID.
fn handle_get_read_model(model_type: &str, id: &str, state: &AppState) -> SocketResponse {
    let key = format!("rm/{}/{}", model_type, id);
    match state.db.get(CF_RM, &key) {
        Ok(Some(value)) => match serde_json::from_slice::<serde_json::Value>(&value) {
            Ok(json) => SocketResponse::ok(json),
            Err(e) => SocketResponse::err(format!("Failed to parse JSON: {}", e)),
        },
        Ok(None) => SocketResponse::err(format!("Not found: {}/{}", model_type, id)),
        Err(e) => SocketResponse::err(e.to_string()),
    }
}
