//! Query functions for node read models.

use chrono::NaiveDate;
use uuid::Uuid;

use crate::infra::{DbResult, RocksDb, CF_IDX, CF_RM};

use super::types::TaskStatus;
use super::views::NodeView;

// ============================================================================
// Generic queries
// ============================================================================

/// List all non-deleted nodes.
pub fn list_nodes(db: &RocksDb) -> DbResult<Vec<NodeView>> {
    let entries = db.prefix_scan_json::<NodeView>(CF_RM, "rm/node/")?;
    Ok(entries
        .into_iter()
        .map(|(_, v)| v)
        .filter(|n| !n.deleted)
        .collect())
}

/// List nodes by kind (uses index).
pub fn list_nodes_by_kind(db: &RocksDb, kind: &str) -> DbResult<Vec<NodeView>> {
    let prefix = format!("idx/node_by_kind/{}/", kind);
    let index_keys = db.prefix_scan_keys(CF_IDX, &prefix)?;

    let mut nodes = Vec::new();
    for idx_key in index_keys {
        if let Some(node_id_str) = idx_key.strip_prefix(&prefix) {
            if let Ok(node_id) = node_id_str.parse::<Uuid>() {
                let node_key = format!("rm/node/{}", node_id);
                if let Some(node) = db.get_json::<NodeView>(CF_RM, &node_key)? {
                    if !node.deleted {
                        nodes.push(node);
                    }
                }
            }
        }
    }

    Ok(nodes)
}

/// Get a node by ID.
pub fn get_node(db: &RocksDb, id: Uuid) -> DbResult<NodeView> {
    let key = format!("rm/node/{}", id);
    let node = db
        .get_json::<NodeView>(CF_RM, &key)?
        .ok_or_else(|| crate::infra::DbError::NotFound(format!("Node {} not found", id)))?;

    if node.deleted {
        return Err(crate::infra::DbError::NotFound(format!(
            "Node {} not found",
            id
        )));
    }

    Ok(node)
}

/// Search nodes by title (scan, no index).
pub fn search_nodes(db: &RocksDb, query: &str, kind_filter: Option<&str>) -> DbResult<Vec<NodeView>> {
    let query_lower = query.to_lowercase();
    let entries = db.prefix_scan_json::<NodeView>(CF_RM, "rm/node/")?;
    Ok(entries
        .into_iter()
        .map(|(_, v)| v)
        .filter(|n| {
            if n.deleted {
                return false;
            }
            if let Some(kind) = kind_filter {
                if n.kind.kind_name() != kind {
                    return false;
                }
            }
            n.title.to_lowercase().contains(&query_lower)
                || n.body.to_lowercase().contains(&query_lower)
        })
        .collect())
}

/// List nodes by owner (uses index).
pub fn list_nodes_by_owner(db: &RocksDb, owner_id: Uuid) -> DbResult<Vec<NodeView>> {
    let prefix = format!("idx/node_by_owner/{}/", owner_id);
    let index_keys = db.prefix_scan_keys(CF_IDX, &prefix)?;

    let mut nodes = Vec::new();
    for idx_key in index_keys {
        if let Some(node_id_str) = idx_key.strip_prefix(&prefix) {
            if let Ok(node_id) = node_id_str.parse::<Uuid>() {
                let node_key = format!("rm/node/{}", node_id);
                if let Some(node) = db.get_json::<NodeView>(CF_RM, &node_key)? {
                    if !node.deleted {
                        nodes.push(node);
                    }
                }
            }
        }
    }

    Ok(nodes)
}

// ============================================================================
// Task-specific queries
// ============================================================================

/// List tasks by status (uses index).
pub fn list_tasks_by_status(db: &RocksDb, status: TaskStatus) -> DbResult<Vec<NodeView>> {
    let prefix = format!("idx/task_by_status/{}/", status.as_str());
    let index_keys = db.prefix_scan_keys(CF_IDX, &prefix)?;

    let mut tasks = Vec::new();
    for idx_key in index_keys {
        if let Some(node_id_str) = idx_key.strip_prefix(&prefix) {
            if let Ok(node_id) = node_id_str.parse::<Uuid>() {
                let node_key = format!("rm/node/{}", node_id);
                if let Some(node) = db.get_json::<NodeView>(CF_RM, &node_key)? {
                    if !node.deleted {
                        tasks.push(node);
                    }
                }
            }
        }
    }

    Ok(tasks)
}

/// List tasks by project (uses index).
pub fn list_tasks_by_project(db: &RocksDb, project_id: Uuid) -> DbResult<Vec<NodeView>> {
    let prefix = format!("idx/task_by_project/{}/", project_id);
    let index_keys = db.prefix_scan_keys(CF_IDX, &prefix)?;

    let mut tasks = Vec::new();
    for idx_key in index_keys {
        if let Some(node_id_str) = idx_key.strip_prefix(&prefix) {
            if let Ok(node_id) = node_id_str.parse::<Uuid>() {
                let node_key = format!("rm/node/{}", node_id);
                if let Some(node) = db.get_json::<NodeView>(CF_RM, &node_key)? {
                    if !node.deleted {
                        tasks.push(node);
                    }
                }
            }
        }
    }

    Ok(tasks)
}

/// List tasks by due date range (uses index).
pub fn list_tasks_by_due_date(
    db: &RocksDb,
    from: NaiveDate,
    to: NaiveDate,
) -> DbResult<Vec<NodeView>> {
    // Scan the due date index prefix and filter by date range
    let prefix = "idx/task_by_due/";
    let index_keys = db.prefix_scan_keys(CF_IDX, prefix)?;

    let mut tasks = Vec::new();
    for idx_key in index_keys {
        // Key format: idx/task_by_due/{date}/{id}
        let parts: Vec<&str> = idx_key.split('/').collect();
        if parts.len() >= 4 {
            if let Ok(date) = parts[2].parse::<NaiveDate>() {
                if date >= from && date <= to {
                    if let Ok(node_id) = parts[3].parse::<Uuid>() {
                        let node_key = format!("rm/node/{}", node_id);
                        if let Some(node) = db.get_json::<NodeView>(CF_RM, &node_key)? {
                            if !node.deleted {
                                tasks.push(node);
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(tasks)
}

// ============================================================================
// Blog-specific queries
// ============================================================================

/// List published blog posts (uses index).
pub fn list_published_posts(db: &RocksDb) -> DbResult<Vec<NodeView>> {
    let prefix = "idx/blog_published/";
    let index_keys = db.prefix_scan_keys(CF_IDX, prefix)?;

    let mut posts = Vec::new();
    for idx_key in index_keys {
        if let Some(node_id_str) = idx_key.strip_prefix(prefix) {
            if let Ok(node_id) = node_id_str.parse::<Uuid>() {
                let node_key = format!("rm/node/{}", node_id);
                if let Some(node) = db.get_json::<NodeView>(CF_RM, &node_key)? {
                    if !node.deleted {
                        posts.push(node);
                    }
                }
            }
        }
    }

    Ok(posts)
}

// ============================================================================
// Graph queries
// ============================================================================

/// Get outgoing links from a node.
pub fn get_outgoing_links(db: &RocksDb, node_id: Uuid) -> DbResult<Vec<Uuid>> {
    let prefix = format!("idx/link_from/{}/", node_id);
    let index_keys = db.prefix_scan_keys(CF_IDX, &prefix)?;

    let mut links = Vec::new();
    for idx_key in index_keys {
        if let Some(to_id_str) = idx_key.strip_prefix(&prefix) {
            if let Ok(to_id) = to_id_str.parse::<Uuid>() {
                links.push(to_id);
            }
        }
    }

    Ok(links)
}

/// Get backlinks to a node.
pub fn get_backlinks(db: &RocksDb, node_id: Uuid) -> DbResult<Vec<Uuid>> {
    let prefix = format!("idx/link_to/{}/", node_id);
    let index_keys = db.prefix_scan_keys(CF_IDX, &prefix)?;

    let mut links = Vec::new();
    for idx_key in index_keys {
        if let Some(from_id_str) = idx_key.strip_prefix(&prefix) {
            if let Ok(from_id) = from_id_str.parse::<Uuid>() {
                links.push(from_id);
            }
        }
    }

    Ok(links)
}
