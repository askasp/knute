use crate::infra::event_log::EventEnvelope;
use crate::infra::{DbResult, SharedDb, WriteBatch, CF_IDX, CF_RM};
use crate::projections::Projector;

use super::super::events::{NodeEvent, STREAM_KIND_NODE};
use super::super::types::NodeKind;
use super::super::views::NodeView;

/// Key for node read model: rm/node/{id}
fn node_key(id: &uuid::Uuid) -> String {
    format!("rm/node/{}", id)
}

/// Key for nodes by kind index: idx/node_by_kind/{kind}/{id}
fn node_by_kind_key(kind: &str, id: &uuid::Uuid) -> String {
    format!("idx/node_by_kind/{}/{}", kind, id)
}

/// Key for nodes by owner index: idx/node_by_owner/{owner_id}/{id}
fn node_by_owner_key(owner_id: &uuid::Uuid, id: &uuid::Uuid) -> String {
    format!("idx/node_by_owner/{}/{}", owner_id, id)
}

/// Key for tasks by status index: idx/task_by_status/{status}/{id}
fn task_by_status_key(status: &str, id: &uuid::Uuid) -> String {
    format!("idx/task_by_status/{}/{}", status, id)
}

/// Key for tasks by project index: idx/task_by_project/{project_id}/{id}
fn task_by_project_key(project_id: &uuid::Uuid, id: &uuid::Uuid) -> String {
    format!("idx/task_by_project/{}/{}", project_id, id)
}

/// Key for tasks by due date index: idx/task_by_due/{date}/{id}
fn task_by_due_key(date: &chrono::NaiveDate, id: &uuid::Uuid) -> String {
    format!("idx/task_by_due/{}/{}", date, id)
}

/// Key for published blog posts index: idx/blog_published/{id}
fn blog_published_key(id: &uuid::Uuid) -> String {
    format!("idx/blog_published/{}", id)
}

pub struct NodeViewProjector {
    db: SharedDb,
}

impl NodeViewProjector {
    pub fn new(db: SharedDb) -> Self {
        Self { db }
    }
}

impl Projector for NodeViewProjector {
    fn name(&self) -> &'static str {
        "node_view"
    }

    fn version(&self) -> u32 {
        1
    }

    fn handle(&self, event: &EventEnvelope, batch: &mut WriteBatch) -> DbResult<()> {
        // Only handle node stream events
        if event.stream_key.kind != STREAM_KIND_NODE {
            return Ok(());
        }

        let node_event: NodeEvent = match event.payload_as() {
            Ok(e) => e,
            Err(_) => return Ok(()), // Skip events we don't understand
        };

        match node_event {
            NodeEvent::Created(e) => {
                let view = NodeView {
                    id: e.id,
                    title: e.title,
                    body: e.body,
                    kind: e.kind.clone(),
                    created_by: e.created_by,
                    created_at_ms: event.metadata.timestamp_ms,
                    updated_at_ms: event.metadata.timestamp_ms,
                    deleted: false,
                };

                batch.put_json(CF_RM, &node_key(&e.id), &view)?;
                batch.put(CF_IDX, &node_by_kind_key(e.kind.kind_name(), &e.id), Vec::new());
                batch.put(CF_IDX, &node_by_owner_key(&e.created_by, &e.id), Vec::new());

                // Type-specific indexes
                match &e.kind {
                    NodeKind::Task { status, due_date, project_id, .. } => {
                        batch.put(CF_IDX, &task_by_status_key(status.as_str(), &e.id), Vec::new());
                        if let Some(due) = due_date {
                            batch.put(CF_IDX, &task_by_due_key(due, &e.id), Vec::new());
                        }
                        if let Some(pid) = project_id {
                            batch.put(CF_IDX, &task_by_project_key(pid, &e.id), Vec::new());
                        }
                    }
                    NodeKind::BlogPost { published, .. } if *published => {
                        batch.put(CF_IDX, &blog_published_key(&e.id), Vec::new());
                    }
                    _ => {}
                }
            }

            NodeEvent::Updated(e) => {
                let key = node_key(&e.id);
                if let Some(mut view) = self.db.get_json::<NodeView>(CF_RM, &key)? {
                    view.title = e.title;
                    view.body = e.body;
                    view.updated_at_ms = event.metadata.timestamp_ms;
                    batch.put_json(CF_RM, &key, &view)?;
                }
            }

            NodeEvent::Deleted(e) => {
                let key = node_key(&e.id);
                if let Some(mut view) = self.db.get_json::<NodeView>(CF_RM, &key)? {
                    // Remove indexes
                    batch.delete(CF_IDX, &node_by_kind_key(view.kind.kind_name(), &e.id));
                    batch.delete(CF_IDX, &node_by_owner_key(&view.created_by, &e.id));

                    // Type-specific index cleanup
                    match &view.kind {
                        NodeKind::Task { status, due_date, project_id, .. } => {
                            batch.delete(CF_IDX, &task_by_status_key(status.as_str(), &e.id));
                            if let Some(due) = due_date {
                                batch.delete(CF_IDX, &task_by_due_key(due, &e.id));
                            }
                            if let Some(pid) = project_id {
                                batch.delete(CF_IDX, &task_by_project_key(pid, &e.id));
                            }
                        }
                        NodeKind::BlogPost { published, .. } if *published => {
                            batch.delete(CF_IDX, &blog_published_key(&e.id));
                        }
                        _ => {}
                    }

                    // Soft delete
                    view.deleted = true;
                    view.updated_at_ms = event.metadata.timestamp_ms;
                    batch.put_json(CF_RM, &key, &view)?;
                }
            }

            NodeEvent::TaskStatusChanged(e) => {
                let key = node_key(&e.id);
                if let Some(mut view) = self.db.get_json::<NodeView>(CF_RM, &key)? {
                    if let NodeKind::Task { ref status, .. } = view.kind {
                        // Remove old status index
                        batch.delete(CF_IDX, &task_by_status_key(status.as_str(), &e.id));
                    }
                    // Update kind with new status
                    if let NodeKind::Task { ref mut status, .. } = view.kind {
                        *status = e.status;
                    }
                    // Add new status index
                    batch.put(CF_IDX, &task_by_status_key(e.status.as_str(), &e.id), Vec::new());
                    view.updated_at_ms = event.metadata.timestamp_ms;
                    batch.put_json(CF_RM, &key, &view)?;
                }
            }

            NodeEvent::DueDateSet(e) => {
                let key = node_key(&e.id);
                if let Some(mut view) = self.db.get_json::<NodeView>(CF_RM, &key)? {
                    if let NodeKind::Task { ref due_date, .. } = view.kind {
                        // Remove old due date index
                        if let Some(old_due) = due_date {
                            batch.delete(CF_IDX, &task_by_due_key(old_due, &e.id));
                        }
                    }
                    // Update kind with new due date
                    if let NodeKind::Task { ref mut due_date, .. } = view.kind {
                        *due_date = e.due_date;
                    }
                    // Add new due date index
                    if let Some(new_due) = &e.due_date {
                        batch.put(CF_IDX, &task_by_due_key(new_due, &e.id), Vec::new());
                    }
                    view.updated_at_ms = event.metadata.timestamp_ms;
                    batch.put_json(CF_RM, &key, &view)?;
                }
            }

            NodeEvent::PrioritySet(e) => {
                let key = node_key(&e.id);
                if let Some(mut view) = self.db.get_json::<NodeView>(CF_RM, &key)? {
                    if let NodeKind::Task { ref mut priority, .. } = view.kind {
                        *priority = e.priority;
                    }
                    view.updated_at_ms = event.metadata.timestamp_ms;
                    batch.put_json(CF_RM, &key, &view)?;
                }
            }

            NodeEvent::AssignedToProject(e) => {
                let key = node_key(&e.id);
                if let Some(mut view) = self.db.get_json::<NodeView>(CF_RM, &key)? {
                    if let NodeKind::Task { ref project_id, .. } = view.kind {
                        // Remove old project index
                        if let Some(old_pid) = project_id {
                            batch.delete(CF_IDX, &task_by_project_key(old_pid, &e.id));
                        }
                    }
                    // Update kind with new project
                    if let NodeKind::Task { ref mut project_id, .. } = view.kind {
                        *project_id = e.project_id;
                    }
                    // Add new project index
                    if let Some(new_pid) = &e.project_id {
                        batch.put(CF_IDX, &task_by_project_key(new_pid, &e.id), Vec::new());
                    }
                    view.updated_at_ms = event.metadata.timestamp_ms;
                    batch.put_json(CF_RM, &key, &view)?;
                }
            }

            NodeEvent::Published(e) => {
                let key = node_key(&e.id);
                if let Some(mut view) = self.db.get_json::<NodeView>(CF_RM, &key)? {
                    if let NodeKind::BlogPost { ref mut published, .. } = view.kind {
                        *published = true;
                    }
                    batch.put(CF_IDX, &blog_published_key(&e.id), Vec::new());
                    view.updated_at_ms = event.metadata.timestamp_ms;
                    batch.put_json(CF_RM, &key, &view)?;
                }
            }

            NodeEvent::Unpublished(e) => {
                let key = node_key(&e.id);
                if let Some(mut view) = self.db.get_json::<NodeView>(CF_RM, &key)? {
                    if let NodeKind::BlogPost { ref mut published, .. } = view.kind {
                        *published = false;
                    }
                    batch.delete(CF_IDX, &blog_published_key(&e.id));
                    view.updated_at_ms = event.metadata.timestamp_ms;
                    batch.put_json(CF_RM, &key, &view)?;
                }
            }

            NodeEvent::SlugChanged(e) => {
                let key = node_key(&e.id);
                if let Some(mut view) = self.db.get_json::<NodeView>(CF_RM, &key)? {
                    if let NodeKind::BlogPost { ref mut slug, .. } = view.kind {
                        *slug = e.slug;
                    }
                    view.updated_at_ms = event.metadata.timestamp_ms;
                    batch.put_json(CF_RM, &key, &view)?;
                }
            }

            NodeEvent::ProjectStatusChanged(e) => {
                let key = node_key(&e.id);
                if let Some(mut view) = self.db.get_json::<NodeView>(CF_RM, &key)? {
                    if let NodeKind::Project { ref mut status } = view.kind {
                        *status = e.status;
                    }
                    view.updated_at_ms = event.metadata.timestamp_ms;
                    batch.put_json(CF_RM, &key, &view)?;
                }
            }
        }

        Ok(())
    }
}
