use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::infra::event_log::{EventMetadata, EventStore, StreamKey};
use crate::infra::DbResult;

use super::events::{
    AssignedToProject, DueDateSet, NodeCreated, NodeDeleted, NodeEvent, NodeUpdated, PrioritySet,
    ProjectStatusChanged, Published, SlugChanged, TaskStatusChanged, Unpublished, STREAM_KIND_NODE,
};
use super::types::{NodeKind, Priority, ProjectStatus, TaskStatus};

/// All commands for the node domain.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NodeCommand {
    // Generic
    /// Create a new node
    Create {
        title: String,
        body: String,
        kind: NodeKind,
    },
    /// Update an existing node
    Update {
        id: Uuid,
        title: String,
        body: String,
    },
    /// Delete a node
    Delete { id: Uuid },

    // Task-specific
    /// Set task status
    SetTaskStatus { id: Uuid, status: TaskStatus },
    /// Set task due date
    SetDueDate { id: Uuid, due_date: Option<NaiveDate> },
    /// Set task priority
    SetPriority { id: Uuid, priority: Priority },
    /// Assign task to project
    AssignToProject {
        task_id: Uuid,
        project_id: Option<Uuid>,
    },

    // BlogPost-specific
    /// Publish a blog post
    Publish { id: Uuid },
    /// Unpublish a blog post
    Unpublish { id: Uuid },
    /// Set blog post slug
    SetSlug { id: Uuid, slug: String },

    // Project-specific
    /// Set project status
    SetProjectStatus { id: Uuid, status: ProjectStatus },
}

/// Result of executing a command.
#[derive(Debug, Serialize, ToSchema)]
pub struct CommandResult {
    /// Whether the command succeeded
    pub ok: bool,
    /// ID of created/affected entity (if applicable)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<Uuid>,
}

impl CommandResult {
    pub fn ok() -> Self {
        Self { ok: true, id: None }
    }

    pub fn created(id: Uuid) -> Self {
        Self { ok: true, id: Some(id) }
    }
}

impl NodeCommand {
    /// Execute this command against the event store.
    pub fn execute(self, event_store: &EventStore, actor_id: Uuid) -> DbResult<CommandResult> {
        match self {
            // Generic
            NodeCommand::Create { title, body, kind } => {
                let id = create_node(event_store, actor_id, title, body, kind)?;
                Ok(CommandResult::created(id))
            }
            NodeCommand::Update { id, title, body } => {
                update_node(event_store, actor_id, id, title, body)?;
                Ok(CommandResult::ok())
            }
            NodeCommand::Delete { id } => {
                delete_node(event_store, actor_id, id)?;
                Ok(CommandResult::ok())
            }

            // Task-specific
            NodeCommand::SetTaskStatus { id, status } => {
                set_task_status(event_store, actor_id, id, status)?;
                Ok(CommandResult::ok())
            }
            NodeCommand::SetDueDate { id, due_date } => {
                set_due_date(event_store, actor_id, id, due_date)?;
                Ok(CommandResult::ok())
            }
            NodeCommand::SetPriority { id, priority } => {
                set_priority(event_store, actor_id, id, priority)?;
                Ok(CommandResult::ok())
            }
            NodeCommand::AssignToProject { task_id, project_id } => {
                assign_to_project(event_store, actor_id, task_id, project_id)?;
                Ok(CommandResult::ok())
            }

            // BlogPost-specific
            NodeCommand::Publish { id } => {
                publish(event_store, actor_id, id)?;
                Ok(CommandResult::ok())
            }
            NodeCommand::Unpublish { id } => {
                unpublish(event_store, actor_id, id)?;
                Ok(CommandResult::ok())
            }
            NodeCommand::SetSlug { id, slug } => {
                set_slug(event_store, actor_id, id, slug)?;
                Ok(CommandResult::ok())
            }

            // Project-specific
            NodeCommand::SetProjectStatus { id, status } => {
                set_project_status(event_store, actor_id, id, status)?;
                Ok(CommandResult::ok())
            }
        }
    }
}

/// Helper to load and validate a node exists and is not deleted
fn load_node_state(
    event_store: &EventStore,
    node_id: Uuid,
) -> DbResult<(Vec<crate::infra::event_log::EventEnvelope>, NodeKind)> {
    let stream = StreamKey::new(STREAM_KIND_NODE, node_id);
    let events = event_store.load_stream(&stream)?;

    let mut node_kind: Option<NodeKind> = None;
    let mut is_deleted = false;

    for event in &events {
        if let Ok(node_event) = event.payload_as::<NodeEvent>() {
            match node_event {
                NodeEvent::Created(e) => node_kind = Some(e.kind),
                NodeEvent::Deleted(_) => is_deleted = true,
                // Track kind changes from type-specific events
                NodeEvent::TaskStatusChanged(e) => {
                    if let Some(NodeKind::Task { ref mut status, .. }) = node_kind {
                        *status = e.status;
                    }
                }
                NodeEvent::DueDateSet(e) => {
                    if let Some(NodeKind::Task { ref mut due_date, .. }) = node_kind {
                        *due_date = e.due_date;
                    }
                }
                NodeEvent::PrioritySet(e) => {
                    if let Some(NodeKind::Task { ref mut priority, .. }) = node_kind {
                        *priority = e.priority;
                    }
                }
                NodeEvent::AssignedToProject(e) => {
                    if let Some(NodeKind::Task { ref mut project_id, .. }) = node_kind {
                        *project_id = e.project_id;
                    }
                }
                NodeEvent::Published(_) => {
                    if let Some(NodeKind::BlogPost { ref mut published, .. }) = node_kind {
                        *published = true;
                    }
                }
                NodeEvent::Unpublished(_) => {
                    if let Some(NodeKind::BlogPost { ref mut published, .. }) = node_kind {
                        *published = false;
                    }
                }
                NodeEvent::SlugChanged(e) => {
                    if let Some(NodeKind::BlogPost { ref mut slug, .. }) = node_kind {
                        *slug = e.slug;
                    }
                }
                NodeEvent::ProjectStatusChanged(e) => {
                    if let Some(NodeKind::Project { ref mut status }) = node_kind {
                        *status = e.status;
                    }
                }
                _ => {}
            }
        }
    }

    match node_kind {
        Some(kind) if !is_deleted => Ok((events, kind)),
        _ => Err(crate::infra::DbError::NotFound(format!(
            "Node {} not found",
            node_id
        ))),
    }
}

/// Create a new node.
pub fn create_node(
    event_store: &EventStore,
    actor_id: Uuid,
    title: String,
    body: String,
    kind: NodeKind,
) -> DbResult<Uuid> {
    let node_id = Uuid::new_v4();
    let stream = StreamKey::new(STREAM_KIND_NODE, node_id);

    let event = NodeEvent::Created(NodeCreated {
        id: node_id,
        title,
        body,
        kind,
        created_by: actor_id,
    });

    let metadata = EventMetadata::new().with_actor(actor_id);

    // New stream, expect version 0
    event_store.append_event(&stream, event.event_type(), &event, metadata, Some(0))?;

    Ok(node_id)
}

/// Update an existing node.
pub fn update_node(
    event_store: &EventStore,
    actor_id: Uuid,
    node_id: Uuid,
    title: String,
    body: String,
) -> DbResult<()> {
    let (events, _) = load_node_state(event_store, node_id)?;

    let expected_version = events.len() as u64;
    let stream = StreamKey::new(STREAM_KIND_NODE, node_id);

    let event = NodeEvent::Updated(NodeUpdated {
        id: node_id,
        title,
        body,
    });

    let metadata = EventMetadata::new().with_actor(actor_id);
    event_store.append_event(&stream, event.event_type(), &event, metadata, Some(expected_version))?;

    Ok(())
}

/// Delete a node.
pub fn delete_node(event_store: &EventStore, actor_id: Uuid, node_id: Uuid) -> DbResult<()> {
    let (events, _) = load_node_state(event_store, node_id)?;

    let expected_version = events.len() as u64;
    let stream = StreamKey::new(STREAM_KIND_NODE, node_id);

    let event = NodeEvent::Deleted(NodeDeleted { id: node_id });

    let metadata = EventMetadata::new().with_actor(actor_id);
    event_store.append_event(&stream, event.event_type(), &event, metadata, Some(expected_version))?;

    Ok(())
}

/// Set task status.
pub fn set_task_status(
    event_store: &EventStore,
    actor_id: Uuid,
    node_id: Uuid,
    status: TaskStatus,
) -> DbResult<()> {
    let (events, kind) = load_node_state(event_store, node_id)?;

    if !matches!(kind, NodeKind::Task { .. }) {
        return Err(crate::infra::DbError::InvalidOperation(format!(
            "Node {} is not a task",
            node_id
        )));
    }

    let expected_version = events.len() as u64;
    let stream = StreamKey::new(STREAM_KIND_NODE, node_id);

    let event = NodeEvent::TaskStatusChanged(TaskStatusChanged {
        id: node_id,
        status,
    });

    let metadata = EventMetadata::new().with_actor(actor_id);
    event_store.append_event(&stream, event.event_type(), &event, metadata, Some(expected_version))?;

    Ok(())
}

/// Set task due date.
pub fn set_due_date(
    event_store: &EventStore,
    actor_id: Uuid,
    node_id: Uuid,
    due_date: Option<NaiveDate>,
) -> DbResult<()> {
    let (events, kind) = load_node_state(event_store, node_id)?;

    if !matches!(kind, NodeKind::Task { .. }) {
        return Err(crate::infra::DbError::InvalidOperation(format!(
            "Node {} is not a task",
            node_id
        )));
    }

    let expected_version = events.len() as u64;
    let stream = StreamKey::new(STREAM_KIND_NODE, node_id);

    let event = NodeEvent::DueDateSet(DueDateSet {
        id: node_id,
        due_date,
    });

    let metadata = EventMetadata::new().with_actor(actor_id);
    event_store.append_event(&stream, event.event_type(), &event, metadata, Some(expected_version))?;

    Ok(())
}

/// Set task priority.
pub fn set_priority(
    event_store: &EventStore,
    actor_id: Uuid,
    node_id: Uuid,
    priority: Priority,
) -> DbResult<()> {
    let (events, kind) = load_node_state(event_store, node_id)?;

    if !matches!(kind, NodeKind::Task { .. }) {
        return Err(crate::infra::DbError::InvalidOperation(format!(
            "Node {} is not a task",
            node_id
        )));
    }

    let expected_version = events.len() as u64;
    let stream = StreamKey::new(STREAM_KIND_NODE, node_id);

    let event = NodeEvent::PrioritySet(PrioritySet {
        id: node_id,
        priority,
    });

    let metadata = EventMetadata::new().with_actor(actor_id);
    event_store.append_event(&stream, event.event_type(), &event, metadata, Some(expected_version))?;

    Ok(())
}

/// Assign task to project.
pub fn assign_to_project(
    event_store: &EventStore,
    actor_id: Uuid,
    task_id: Uuid,
    project_id: Option<Uuid>,
) -> DbResult<()> {
    let (events, kind) = load_node_state(event_store, task_id)?;

    if !matches!(kind, NodeKind::Task { .. }) {
        return Err(crate::infra::DbError::InvalidOperation(format!(
            "Node {} is not a task",
            task_id
        )));
    }

    // If project_id is provided, verify the project exists
    if let Some(pid) = project_id {
        let (_, project_kind) = load_node_state(event_store, pid)?;
        if !matches!(project_kind, NodeKind::Project { .. }) {
            return Err(crate::infra::DbError::InvalidOperation(format!(
                "Node {} is not a project",
                pid
            )));
        }
    }

    let expected_version = events.len() as u64;
    let stream = StreamKey::new(STREAM_KIND_NODE, task_id);

    let event = NodeEvent::AssignedToProject(AssignedToProject {
        id: task_id,
        project_id,
    });

    let metadata = EventMetadata::new().with_actor(actor_id);
    event_store.append_event(&stream, event.event_type(), &event, metadata, Some(expected_version))?;

    Ok(())
}

/// Publish a blog post.
pub fn publish(event_store: &EventStore, actor_id: Uuid, node_id: Uuid) -> DbResult<()> {
    let (events, kind) = load_node_state(event_store, node_id)?;

    if !matches!(kind, NodeKind::BlogPost { .. }) {
        return Err(crate::infra::DbError::InvalidOperation(format!(
            "Node {} is not a blog post",
            node_id
        )));
    }

    let expected_version = events.len() as u64;
    let stream = StreamKey::new(STREAM_KIND_NODE, node_id);

    let event = NodeEvent::Published(Published { id: node_id });

    let metadata = EventMetadata::new().with_actor(actor_id);
    event_store.append_event(&stream, event.event_type(), &event, metadata, Some(expected_version))?;

    Ok(())
}

/// Unpublish a blog post.
pub fn unpublish(event_store: &EventStore, actor_id: Uuid, node_id: Uuid) -> DbResult<()> {
    let (events, kind) = load_node_state(event_store, node_id)?;

    if !matches!(kind, NodeKind::BlogPost { .. }) {
        return Err(crate::infra::DbError::InvalidOperation(format!(
            "Node {} is not a blog post",
            node_id
        )));
    }

    let expected_version = events.len() as u64;
    let stream = StreamKey::new(STREAM_KIND_NODE, node_id);

    let event = NodeEvent::Unpublished(Unpublished { id: node_id });

    let metadata = EventMetadata::new().with_actor(actor_id);
    event_store.append_event(&stream, event.event_type(), &event, metadata, Some(expected_version))?;

    Ok(())
}

/// Set blog post slug.
pub fn set_slug(
    event_store: &EventStore,
    actor_id: Uuid,
    node_id: Uuid,
    slug: String,
) -> DbResult<()> {
    let (events, kind) = load_node_state(event_store, node_id)?;

    if !matches!(kind, NodeKind::BlogPost { .. }) {
        return Err(crate::infra::DbError::InvalidOperation(format!(
            "Node {} is not a blog post",
            node_id
        )));
    }

    let expected_version = events.len() as u64;
    let stream = StreamKey::new(STREAM_KIND_NODE, node_id);

    let event = NodeEvent::SlugChanged(SlugChanged {
        id: node_id,
        slug,
    });

    let metadata = EventMetadata::new().with_actor(actor_id);
    event_store.append_event(&stream, event.event_type(), &event, metadata, Some(expected_version))?;

    Ok(())
}

/// Set project status.
pub fn set_project_status(
    event_store: &EventStore,
    actor_id: Uuid,
    node_id: Uuid,
    status: ProjectStatus,
) -> DbResult<()> {
    let (events, kind) = load_node_state(event_store, node_id)?;

    if !matches!(kind, NodeKind::Project { .. }) {
        return Err(crate::infra::DbError::InvalidOperation(format!(
            "Node {} is not a project",
            node_id
        )));
    }

    let expected_version = events.len() as u64;
    let stream = StreamKey::new(STREAM_KIND_NODE, node_id);

    let event = NodeEvent::ProjectStatusChanged(ProjectStatusChanged {
        id: node_id,
        status,
    });

    let metadata = EventMetadata::new().with_actor(actor_id);
    event_store.append_event(&stream, event.event_type(), &event, metadata, Some(expected_version))?;

    Ok(())
}
