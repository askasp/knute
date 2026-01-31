use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::types::{NodeKind, Priority, ProjectStatus, TaskStatus};

pub const STREAM_KIND_NODE: &str = "node";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NodeEvent {
    // Core CRUD
    Created(NodeCreated),
    Updated(NodeUpdated),
    Deleted(NodeDeleted),

    // Task-specific
    TaskStatusChanged(TaskStatusChanged),
    DueDateSet(DueDateSet),
    PrioritySet(PrioritySet),
    AssignedToProject(AssignedToProject),

    // BlogPost-specific
    Published(Published),
    Unpublished(Unpublished),
    SlugChanged(SlugChanged),

    // Project-specific
    ProjectStatusChanged(ProjectStatusChanged),
}

impl NodeEvent {
    pub fn event_type(&self) -> &'static str {
        match self {
            NodeEvent::Created(_) => "node_created",
            NodeEvent::Updated(_) => "node_updated",
            NodeEvent::Deleted(_) => "node_deleted",
            NodeEvent::TaskStatusChanged(_) => "task_status_changed",
            NodeEvent::DueDateSet(_) => "due_date_set",
            NodeEvent::PrioritySet(_) => "priority_set",
            NodeEvent::AssignedToProject(_) => "assigned_to_project",
            NodeEvent::Published(_) => "published",
            NodeEvent::Unpublished(_) => "unpublished",
            NodeEvent::SlugChanged(_) => "slug_changed",
            NodeEvent::ProjectStatusChanged(_) => "project_status_changed",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeCreated {
    pub id: Uuid,
    pub title: String,
    pub body: String,
    pub kind: NodeKind,
    pub created_by: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeUpdated {
    pub id: Uuid,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeDeleted {
    pub id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskStatusChanged {
    pub id: Uuid,
    pub status: TaskStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DueDateSet {
    pub id: Uuid,
    pub due_date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrioritySet {
    pub id: Uuid,
    pub priority: Priority,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssignedToProject {
    pub id: Uuid,
    pub project_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Published {
    pub id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Unpublished {
    pub id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlugChanged {
    pub id: Uuid,
    pub slug: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectStatusChanged {
    pub id: Uuid,
    pub status: ProjectStatus,
}
