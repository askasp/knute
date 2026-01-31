//! Terminal dashboard for the CQRS backend.
//!
//! Connects to the running server via Unix socket.
//!
//! Run with: cargo run --bin dashboard
//!
//! Keyboard:
//!   Tab       - Switch between panels
//!   1-5       - Jump to panel (Events/Data/Commands/Metrics/Help)
//!   Enter     - Execute command / advance field
//!   Esc       - Cancel command entry
//!   q         - Quit (when not entering command)
//!   r         - Refresh data
//!   /         - Search (in Data panel)

use std::io::{self, stdout, BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use crossterm::{
    event::{self, Event, KeyCode, KeyModifiers},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Gauge, List, ListItem, ListState, Paragraph, Tabs},
    Frame, Terminal,
};
use serde::Deserialize;
use uuid::Uuid;

use serde_json::Value;

use knute::domains::node::{NodeCommand, NodeKind, Priority, TaskStatus};
use knute::infra::socket::{EventData, MetricsSnapshot, ServerStats};

const SOCKET_PATH: &str = "/tmp/knute.sock";
const PAGE_SIZE: usize = 50;

/// Command definitions for the form-based input
#[derive(Debug, Clone)]
struct CommandDef {
    name: &'static str,
    fields: &'static [&'static str],
}

const COMMANDS: &[CommandDef] = &[
    // Note commands
    CommandDef {
        name: "create_note",
        fields: &["title", "body"],
    },
    // Task commands
    CommandDef {
        name: "create_task",
        fields: &["title", "body"],
    },
    CommandDef {
        name: "set_task_status",
        fields: &["id", "status"],
    },
    CommandDef {
        name: "set_due_date",
        fields: &["id", "due_date"],
    },
    CommandDef {
        name: "set_priority",
        fields: &["id", "priority"],
    },
    // BlogPost commands
    CommandDef {
        name: "create_blog_post",
        fields: &["title", "body", "slug"],
    },
    CommandDef {
        name: "publish",
        fields: &["id"],
    },
    CommandDef {
        name: "unpublish",
        fields: &["id"],
    },
    // Project commands
    CommandDef {
        name: "create_project",
        fields: &["title", "body"],
    },
    CommandDef {
        name: "set_project_status",
        fields: &["id", "status"],
    },
    // Comment commands
    CommandDef {
        name: "create_comment",
        fields: &["parent_id", "title", "body"],
    },
    // Generic commands
    CommandDef {
        name: "update_node",
        fields: &["id", "title", "body"],
    },
    CommandDef {
        name: "delete_node",
        fields: &["id"],
    },
    // Query commands
    CommandDef {
        name: "search_nodes",
        fields: &["query"],
    },
    CommandDef {
        name: "nodes_by_owner",
        fields: &["owner_id"],
    },
    // Stress test
    CommandDef {
        name: "stress_test",
        fields: &["num_nodes"],
    },
];

#[derive(Debug, Clone)]
enum InputMode {
    Normal,
    /// Selecting which entity type to browse in Data panel
    SelectingEntityType { selected: usize },
    /// Browsing a specific entity type's list
    BrowsingEntities,
    SelectingCommand { selected: usize },
    FillingField { cmd_idx: usize, field_idx: usize, values: Vec<String> },
    SearchInput,
    /// Viewing a single entity (generic)
    ViewingEntity { index: usize },
    /// Selecting a node to fill a UUID field
    SelectingNodeForField { cmd_idx: usize, field_idx: usize, values: Vec<String>, search: String, selected: usize },
}

#[derive(PartialEq, Clone, Copy)]
enum Panel {
    Events,
    Data,
    Commands,
    Metrics,
    Help,
}

impl Panel {
    fn index(&self) -> usize {
        match self {
            Panel::Events => 0,
            Panel::Data => 1,
            Panel::Commands => 2,
            Panel::Metrics => 3,
            Panel::Help => 4,
        }
    }

    fn from_index(i: usize) -> Self {
        match i % 5 {
            0 => Panel::Events,
            1 => Panel::Data,
            2 => Panel::Commands,
            3 => Panel::Metrics,
            _ => Panel::Help,
        }
    }
}

struct SocketClient {
    stream: Option<UnixStream>,
}

impl SocketClient {
    fn new() -> Self {
        Self { stream: None }
    }

    fn connect(&mut self) -> bool {
        match UnixStream::connect(SOCKET_PATH) {
            Ok(s) => {
                s.set_read_timeout(Some(Duration::from_secs(2))).ok();
                s.set_write_timeout(Some(Duration::from_secs(2))).ok();
                self.stream = Some(s);
                true
            }
            Err(_) => {
                self.stream = None;
                false
            }
        }
    }

    fn is_connected(&self) -> bool {
        self.stream.is_some()
    }

    fn send_request(&mut self, request: &str) -> Result<String, String> {
        if self.stream.is_none() && !self.connect() {
            return Err("Not connected".to_string());
        }

        let stream = self.stream.as_mut().unwrap();

        // Send request
        let mut req = request.to_string();
        if !req.ends_with('\n') {
            req.push('\n');
        }

        if stream.write_all(req.as_bytes()).is_err() {
            self.stream = None;
            return Err("Write failed".to_string());
        }
        stream.flush().ok();

        // Read response
        let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
        let mut response = String::new();
        if reader.read_line(&mut response).is_err() {
            self.stream = None;
            return Err("Read failed".to_string());
        }

        Ok(response)
    }
}

#[derive(Debug, Deserialize)]
struct ApiResponse<T> {
    ok: bool,
    data: Option<T>,
    error: Option<String>,
}

struct App {
    client: SocketClient,
    active_panel: Panel,
    input_mode: InputMode,
    current_input: String,
    command_output: Vec<String>,
    search_query: String,

    cached_stats: Option<ServerStats>,
    cached_metrics: Option<MetricsSnapshot>,
    cached_events: Vec<EventData>,

    // Dynamic read model data
    available_types: Vec<String>,
    current_type_index: usize,
    cached_entities: Vec<Value>,
    filtered_entities: Vec<Value>,

    // Pagination
    current_page: usize,
    total_pages: usize,

    command_list_state: ListState,
    selected_index: usize,

    // Stress test state
    stress_test_remaining: usize,
    stress_test_total: usize,
    stress_test_start: Option<std::time::Instant>,
}

impl App {
    fn new() -> Self {
        let mut command_list_state = ListState::default();
        command_list_state.select(Some(0));

        Self {
            client: SocketClient::new(),
            active_panel: Panel::Events,
            input_mode: InputMode::Normal,
            current_input: String::new(),
            command_output: vec!["Press 'c' or Enter in Commands panel to start".to_string()],
            search_query: String::new(),
            cached_stats: None,
            cached_metrics: None,
            cached_events: Vec::new(),
            available_types: Vec::new(),
            current_type_index: 0,
            cached_entities: Vec::new(),
            filtered_entities: Vec::new(),
            current_page: 0,
            total_pages: 1,
            command_list_state,
            selected_index: 0,
            stress_test_remaining: 0,
            stress_test_total: 0,
            stress_test_start: None,
        }
    }

    fn current_type(&self) -> Option<&str> {
        self.available_types.get(self.current_type_index).map(|s| s.as_str())
    }

    fn refresh_data(&mut self) {
        // Fetch stats
        if let Ok(resp) = self.client.send_request(r#"{"type":"stats"}"#) {
            if let Ok(api_resp) = serde_json::from_str::<ApiResponse<ServerStats>>(&resp) {
                if api_resp.ok {
                    self.cached_stats = api_resp.data;
                }
            }
        }

        // Fetch metrics
        if let Ok(resp) = self.client.send_request(r#"{"type":"metrics"}"#) {
            if let Ok(api_resp) = serde_json::from_str::<ApiResponse<MetricsSnapshot>>(&resp) {
                if api_resp.ok {
                    self.cached_metrics = api_resp.data;
                }
            }
        }

        // Fetch recent events
        let after = self.cached_stats.as_ref().map(|s| s.event_position.saturating_sub(50)).unwrap_or(0);
        let req = format!(r#"{{"type":"events","after":{},"limit":50}}"#, after);
        if let Ok(resp) = self.client.send_request(&req) {
            if let Ok(api_resp) = serde_json::from_str::<ApiResponse<Vec<EventData>>>(&resp) {
                if api_resp.ok {
                    if let Some(events) = api_resp.data {
                        self.cached_events = events;
                    }
                }
            }
        }

        // Fetch available read model types
        if let Ok(resp) = self.client.send_request(r#"{"type":"list_read_model_types"}"#) {
            if let Ok(api_resp) = serde_json::from_str::<ApiResponse<Vec<String>>>(&resp) {
                if api_resp.ok {
                    if let Some(types) = api_resp.data {
                        self.available_types = types;
                    }
                }
            }
        }

        // Fetch current type entities if we have a type selected
        self.refresh_current_type_entities();
    }

    fn refresh_current_type_entities(&mut self) {
        if let Some(model_type) = self.current_type() {
            let model_type = model_type.to_string();
            let req = format!(r#"{{"type":"list_read_models","model_type":"{}"}}"#, model_type);
            if let Ok(resp) = self.client.send_request(&req) {
                if let Ok(api_resp) = serde_json::from_str::<ApiResponse<Vec<Value>>>(&resp) {
                    if api_resp.ok {
                        if let Some(entities) = api_resp.data {
                            self.cached_entities = entities;
                            // Preserve selection during refresh
                            self.apply_filter_preserve_selection();
                        }
                    }
                }
            }
        }
    }

    fn apply_filter(&mut self) {
        self.apply_filter_inner(false);
    }

    fn apply_filter_preserve_selection(&mut self) {
        self.apply_filter_inner(true);
    }

    fn apply_filter_inner(&mut self, preserve_selection: bool) {
        let old_index = self.selected_index;
        let old_page = self.current_page;

        if self.search_query.is_empty() {
            self.filtered_entities = self.cached_entities.clone();
        } else {
            let query_lower = self.search_query.to_lowercase();
            self.filtered_entities = self.cached_entities
                .iter()
                .filter(|e| {
                    // Search in all string values
                    if let Some(obj) = e.as_object() {
                        for value in obj.values() {
                            if let Some(s) = value.as_str() {
                                if s.to_lowercase().contains(&query_lower) {
                                    return true;
                                }
                            }
                        }
                    }
                    false
                })
                .cloned()
                .collect();
        }
        self.update_pagination();

        if preserve_selection {
            // Restore selection, clamped to valid range
            self.current_page = old_page.min(self.total_pages.saturating_sub(1));
            let page_size = self.current_page_entities().len();
            self.selected_index = old_index.min(page_size.saturating_sub(1));
        } else {
            self.selected_index = 0;
        }
    }

    fn update_pagination(&mut self) {
        let total = self.filtered_entities.len();
        self.total_pages = if total == 0 { 1 } else { (total + PAGE_SIZE - 1) / PAGE_SIZE };
        if self.current_page >= self.total_pages {
            self.current_page = self.total_pages.saturating_sub(1);
        }
    }

    fn current_page_entities(&self) -> &[Value] {
        let start = self.current_page * PAGE_SIZE;
        let end = (start + PAGE_SIZE).min(self.filtered_entities.len());
        if start < self.filtered_entities.len() {
            &self.filtered_entities[start..end]
        } else {
            &[]
        }
    }

    fn next_page(&mut self) {
        if self.current_page + 1 < self.total_pages {
            self.current_page += 1;
            self.selected_index = 0;
        }
    }

    fn prev_page(&mut self) {
        if self.current_page > 0 {
            self.current_page -= 1;
            self.selected_index = 0;
        }
    }

    fn start_command_selection(&mut self) {
        self.input_mode = InputMode::SelectingCommand { selected: 0 };
        self.command_list_state.select(Some(0));
    }

    fn start_filling_command(&mut self, cmd_idx: usize) {
        self.input_mode = InputMode::FillingField {
            cmd_idx,
            field_idx: 0,
            values: Vec::new(),
        };
        self.current_input.clear();
    }

    fn start_command_with_prefill(&mut self, cmd_name: &str, prefills: Vec<(&str, String)>) {
        // Find command index
        let cmd_idx = COMMANDS.iter().position(|c| c.name == cmd_name);
        if let Some(cmd_idx) = cmd_idx {
            let cmd = &COMMANDS[cmd_idx];
            let mut values: Vec<String> = Vec::new();
            let mut field_idx = 0;

            // Prefill matching fields
            for (i, field) in cmd.fields.iter().enumerate() {
                if let Some((_, value)) = prefills.iter().find(|(f, _)| f == field) {
                    values.push(value.clone());
                    field_idx = i + 1;
                } else {
                    break;
                }
            }

            // If all fields prefilled, just send the command
            if field_idx >= cmd.fields.len() {
                self.send_command(cmd_idx, values);
                self.input_mode = InputMode::Normal;
            } else {
                self.input_mode = InputMode::FillingField {
                    cmd_idx,
                    field_idx,
                    values,
                };
                self.current_input.clear();
            }
            self.active_panel = Panel::Commands;
        }
    }

    fn is_uuid_field(field_name: &str) -> bool {
        field_name == "id" || field_name == "parent_id" || field_name == "owner_id" || field_name == "project_id"
    }

    fn advance_field(&mut self) {
        // Extract data from input_mode before mutating
        let (cmd_idx, should_send, new_values) = {
            if let InputMode::FillingField { cmd_idx, field_idx, ref mut values } = &mut self.input_mode {
                let cmd = &COMMANDS[*cmd_idx];

                // Handle special input: "me" or "_" generates random UUID
                let value = if self.current_input == "me" || self.current_input == "_" {
                    Uuid::new_v4().to_string()
                } else {
                    self.current_input.clone()
                };

                values.push(value);
                self.current_input.clear();

                if *field_idx + 1 >= cmd.fields.len() {
                    // All fields collected, will send command
                    (*cmd_idx, true, values.clone())
                } else {
                    *field_idx += 1;
                    return;
                }
            } else {
                return;
            }
        };

        // Now we can safely call send_command
        if should_send {
            self.send_command(cmd_idx, new_values);
            self.input_mode = InputMode::Normal;
        }
    }

    fn send_command(&mut self, cmd_idx: usize, values: Vec<String>) {
        let cmd = &COMMANDS[cmd_idx];

        // Handle query commands differently
        match cmd.name {
            "search_nodes" => {
                let query = values.first().cloned().unwrap_or_default();
                self.command_output.push(format!("> search: {}", query));
                self.search_query = query;
                self.apply_filter();
                self.command_output.push(format!("Found {} entities", self.filtered_entities.len()));
                return;
            }
            "nodes_by_owner" => {
                let owner_id = values.first().cloned().unwrap_or_default();
                self.command_output.push(format!("> nodes by owner: {}", &owner_id.get(..8).unwrap_or(&owner_id)));
                let req = format!(r#"{{"type":"query","query":{{"list_nodes_by_owner":"{}"}}}}"#, owner_id);
                match self.client.send_request(&req) {
                    Ok(resp) => {
                        if let Ok(api_resp) = serde_json::from_str::<ApiResponse<Vec<Value>>>(&resp) {
                            if api_resp.ok {
                                if let Some(nodes) = api_resp.data {
                                    self.cached_entities = nodes;
                                    self.apply_filter();
                                    self.command_output.push(format!("Found {} nodes", self.filtered_entities.len()));
                                }
                            } else {
                                self.command_output.push(format!("Error: {}", api_resp.error.unwrap_or_default()));
                            }
                        }
                    }
                    Err(e) => self.command_output.push(format!("Error: {}", e)),
                }
                return;
            }
            "stress_test" => {
                let num_nodes: usize = values.first()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(100);
                self.command_output.push(format!("> stress_test: {} nodes", num_nodes));
                self.stress_test_remaining = num_nodes;
                self.stress_test_total = num_nodes;
                self.stress_test_start = Some(std::time::Instant::now());
                return;
            }
            _ => {}
        }

        // Generate actor_id for write commands
        let actor_id = Uuid::new_v4();

        // Build the NodeCommand based on command type
        let command = match cmd.name {
            "create_note" => {
                NodeCommand::Create {
                    title: values.first().cloned().unwrap_or_default(),
                    body: values.get(1).cloned().unwrap_or_default(),
                    kind: NodeKind::Note,
                }
            }
            "create_task" => {
                NodeCommand::Create {
                    title: values.first().cloned().unwrap_or_default(),
                    body: values.get(1).cloned().unwrap_or_default(),
                    kind: NodeKind::Task {
                        status: TaskStatus::Todo,
                        due_date: None,
                        priority: Priority::Medium,
                        project_id: None,
                    },
                }
            }
            "set_task_status" => {
                let id = values.first().and_then(|s| s.parse().ok()).unwrap_or(Uuid::nil());
                let status = match values.get(1).map(|s| s.as_str()).unwrap_or("todo") {
                    "in_progress" => TaskStatus::InProgress,
                    "done" => TaskStatus::Done,
                    "cancelled" => TaskStatus::Cancelled,
                    _ => TaskStatus::Todo,
                };
                NodeCommand::SetTaskStatus { id, status }
            }
            "set_due_date" => {
                let id = values.first().and_then(|s| s.parse().ok()).unwrap_or(Uuid::nil());
                let due_date = values.get(1).and_then(|s| s.parse().ok());
                NodeCommand::SetDueDate { id, due_date }
            }
            "set_priority" => {
                let id = values.first().and_then(|s| s.parse().ok()).unwrap_or(Uuid::nil());
                let priority = match values.get(1).map(|s| s.as_str()).unwrap_or("medium") {
                    "low" => Priority::Low,
                    "high" => Priority::High,
                    _ => Priority::Medium,
                };
                NodeCommand::SetPriority { id, priority }
            }
            "create_blog_post" => {
                NodeCommand::Create {
                    title: values.first().cloned().unwrap_or_default(),
                    body: values.get(1).cloned().unwrap_or_default(),
                    kind: NodeKind::BlogPost {
                        published: false,
                        slug: values.get(2).cloned().unwrap_or_default(),
                    },
                }
            }
            "publish" => {
                let id = values.first().and_then(|s| s.parse().ok()).unwrap_or(Uuid::nil());
                NodeCommand::Publish { id }
            }
            "unpublish" => {
                let id = values.first().and_then(|s| s.parse().ok()).unwrap_or(Uuid::nil());
                NodeCommand::Unpublish { id }
            }
            "create_project" => {
                NodeCommand::Create {
                    title: values.first().cloned().unwrap_or_default(),
                    body: values.get(1).cloned().unwrap_or_default(),
                    kind: NodeKind::Project {
                        status: knute::domains::node::ProjectStatus::Active,
                    },
                }
            }
            "set_project_status" => {
                let id = values.first().and_then(|s| s.parse().ok()).unwrap_or(Uuid::nil());
                let status = match values.get(1).map(|s| s.as_str()).unwrap_or("active") {
                    "completed" => knute::domains::node::ProjectStatus::Completed,
                    "archived" => knute::domains::node::ProjectStatus::Archived,
                    _ => knute::domains::node::ProjectStatus::Active,
                };
                NodeCommand::SetProjectStatus { id, status }
            }
            "create_comment" => {
                let parent_id = values.first().and_then(|s| s.parse().ok()).unwrap_or(Uuid::nil());
                NodeCommand::Create {
                    title: values.get(1).cloned().unwrap_or_default(),
                    body: values.get(2).cloned().unwrap_or_default(),
                    kind: NodeKind::Comment { parent_id },
                }
            }
            "update_node" => {
                let id = values.first().and_then(|s| s.parse().ok()).unwrap_or(Uuid::nil());
                NodeCommand::Update {
                    id,
                    title: values.get(1).cloned().unwrap_or_default(),
                    body: values.get(2).cloned().unwrap_or_default(),
                }
            }
            "delete_node" => {
                let id = values.first().and_then(|s| s.parse().ok()).unwrap_or(Uuid::nil());
                NodeCommand::Delete { id }
            }
            _ => {
                self.command_output.push(format!("Unknown command: {}", cmd.name));
                return;
            }
        };

        // Build request
        let request = serde_json::json!({
            "type": "command",
            "actor_id": actor_id,
            "command": command,
        });

        self.command_output.push(format!("> {} (actor: {})", cmd.name, &actor_id.to_string()[..8]));

        match self.client.send_request(&request.to_string()) {
            Ok(resp) => {
                if let Ok(api_resp) = serde_json::from_str::<ApiResponse<serde_json::Value>>(&resp) {
                    if api_resp.ok {
                        let data_str = api_resp.data.map(|d| d.to_string()).unwrap_or_default();
                        self.command_output.push(format!("OK: {}", data_str));
                    } else {
                        self.command_output.push(format!("Error: {}", api_resp.error.unwrap_or_default()));
                    }
                } else {
                    self.command_output.push(format!("Response: {}", resp.trim()));
                }
            }
            Err(e) => {
                self.command_output.push(format!("Error: {}", e));
            }
        }

        // Keep output bounded
        while self.command_output.len() > 50 {
            self.command_output.remove(0);
        }

        // Refresh data after command
        self.refresh_data();
    }

    fn cancel_input(&mut self) {
        self.input_mode = InputMode::Normal;
        self.current_input.clear();
    }

    fn get_current_field_name(&self) -> Option<&str> {
        if let InputMode::FillingField { cmd_idx, field_idx, .. } = &self.input_mode {
            COMMANDS.get(*cmd_idx).and_then(|c| c.fields.get(*field_idx)).copied()
        } else {
            None
        }
    }

    fn get_current_command_name(&self) -> Option<&str> {
        match &self.input_mode {
            InputMode::FillingField { cmd_idx, .. } => Some(COMMANDS[*cmd_idx].name),
            InputMode::SelectingCommand { selected } => Some(COMMANDS[*selected].name),
            _ => None,
        }
    }

    /// Get a display string for an entity (first few key fields)
    fn entity_summary(entity: &Value) -> String {
        let mut parts = Vec::new();
        if let Some(obj) = entity.as_object() {
            // Try to show id first (truncated)
            if let Some(id) = obj.get("id").and_then(|v| v.as_str()) {
                parts.push(format!("{}", &id[..8.min(id.len())]));
            }
            // Show kind if present
            if let Some(kind) = obj.get("kind").and_then(|v| v.get("type")).and_then(|v| v.as_str()) {
                parts.push(format!("[{}]", kind));
            }
            // Then title or body (truncated)
            if let Some(title) = obj.get("title").and_then(|v| v.as_str()) {
                let preview: String = title.chars().take(30).collect();
                parts.push(preview);
            } else if let Some(body) = obj.get("body").and_then(|v| v.as_str()) {
                let preview: String = body.chars().take(30).collect();
                parts.push(format!("{}...", preview));
            }
        }
        if parts.is_empty() {
            entity.to_string().chars().take(60).collect()
        } else {
            parts.join(" | ")
        }
    }

    /// Get the current entity at the absolute index (page-aware)
    fn get_current_entity(&self) -> Option<&Value> {
        let page_entities = self.current_page_entities();
        page_entities.get(self.selected_index)
    }

    /// Get entity field as string
    fn get_entity_field(entity: &Value, field: &str) -> Option<String> {
        entity.get(field).and_then(|v| {
            if v.is_string() {
                Some(v.as_str().unwrap().to_string())
            } else {
                Some(v.to_string())
            }
        })
    }

    /// Run a batch of stress test nodes (returns true if more work remains)
    fn run_stress_test_batch(&mut self) -> bool {
        if self.stress_test_remaining == 0 {
            return false;
        }

        // Send up to 200 nodes per batch request for high throughput
        let batch_size = self.stress_test_remaining.min(200);
        let actor_id = Uuid::new_v4();

        // Build batch of commands
        let mut commands = Vec::with_capacity(batch_size);
        for i in 0..batch_size {
            let node_num = self.stress_test_total - self.stress_test_remaining + i + 1;
            commands.push(NodeCommand::Create {
                title: format!("Stress Test Note #{}", node_num),
                body: format!("This is stress test note number {}. Random data: {}", node_num, Uuid::new_v4()),
                kind: NodeKind::Note,
            });
        }

        // Send as single batch request
        let request = serde_json::json!({
            "type": "batch_commands",
            "actor_id": actor_id,
            "commands": commands,
        });

        if self.client.send_request(&request.to_string()).is_err() {
            self.command_output.push("Error: stress test failed".to_string());
            self.stress_test_remaining = 0;
            return false;
        }

        self.stress_test_remaining -= batch_size;
        let done = self.stress_test_total - self.stress_test_remaining;
        let pct = (done * 100) / self.stress_test_total;

        // Update progress in command output (replace last line if it's a progress line)
        let progress_msg = format!("  Progress: {}/{} ({}%)", done, self.stress_test_total, pct);
        if let Some(last) = self.command_output.last() {
            if last.starts_with("  Progress:") {
                self.command_output.pop();
            }
        }
        self.command_output.push(progress_msg);

        if self.stress_test_remaining == 0 {
            if let Some(start) = self.stress_test_start.take() {
                let elapsed = start.elapsed();
                let rate = self.stress_test_total as f64 / elapsed.as_secs_f64();
                self.command_output.push(format!(
                    "  Done! {} nodes in {:.2}s ({:.1} nodes/sec)",
                    self.stress_test_total,
                    elapsed.as_secs_f64(),
                    rate
                ));
            }
            return false;
        }

        true
    }

    /// Check if stress test is running
    fn is_stress_test_running(&self) -> bool {
        self.stress_test_remaining > 0
    }
}

fn main() -> anyhow::Result<()> {
    let mut app = App::new();

    // Try to connect
    if !app.client.connect() {
        eprintln!("Warning: Could not connect to server at {}", SOCKET_PATH);
        eprintln!("Make sure the server is running: cargo run");
    } else {
        app.refresh_data();
    }

    // Setup terminal
    enable_raw_mode()?;
    let mut stdout = stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let result = run_app(&mut terminal, &mut app);

    // Restore terminal
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    result
}

fn run_app(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> anyhow::Result<()> {
    let tick_rate = Duration::from_millis(500);
    let mut last_refresh = std::time::Instant::now();

    loop {
        terminal.draw(|f| ui(f, app))?;

        if event::poll(Duration::from_millis(100))? {
            if let Event::Key(key) = event::read()? {
                match &app.input_mode {
                    InputMode::Normal => {
                        match key.code {
                            KeyCode::Char('q') => return Ok(()),
                            KeyCode::Esc => return Ok(()),
                            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                                return Ok(())
                            }
                            KeyCode::Tab => {
                                app.active_panel = Panel::from_index(app.active_panel.index() + 1);
                                // When entering Data panel, show entity type selector
                                if app.active_panel == Panel::Data {
                                    app.input_mode = InputMode::SelectingEntityType { selected: app.current_type_index };
                                }
                            }
                            KeyCode::Char('1') => app.active_panel = Panel::Events,
                            KeyCode::Char('2') => {
                                app.active_panel = Panel::Data;
                                app.input_mode = InputMode::SelectingEntityType { selected: app.current_type_index };
                            }
                            KeyCode::Char('3') => app.active_panel = Panel::Commands,
                            KeyCode::Char('4') => app.active_panel = Panel::Metrics,
                            KeyCode::Char('5') => app.active_panel = Panel::Help,
                            KeyCode::Char('r') => app.refresh_data(),
                            KeyCode::Char('c') | KeyCode::Enter if app.active_panel == Panel::Commands => {
                                app.start_command_selection();
                            }
                            _ => {}
                        }
                    }
                    InputMode::SelectingEntityType { selected } => {
                        let selected = *selected;
                        let max = app.available_types.len().max(1);
                        match key.code {
                            KeyCode::Esc => {
                                app.input_mode = InputMode::Normal;
                            }
                            KeyCode::Up | KeyCode::Char('k') => {
                                let new_sel = if selected == 0 { max - 1 } else { selected - 1 };
                                app.input_mode = InputMode::SelectingEntityType { selected: new_sel };
                            }
                            KeyCode::Down | KeyCode::Char('j') => {
                                let new_sel = (selected + 1) % max;
                                app.input_mode = InputMode::SelectingEntityType { selected: new_sel };
                            }
                            KeyCode::Enter => {
                                if !app.available_types.is_empty() {
                                    app.current_type_index = selected;
                                    app.selected_index = 0;
                                    app.current_page = 0;
                                    app.search_query.clear();
                                    app.refresh_current_type_entities();
                                    app.input_mode = InputMode::BrowsingEntities;
                                }
                            }
                            KeyCode::Char('q') => return Ok(()),
                            _ => {}
                        }
                    }
                    InputMode::BrowsingEntities => {
                        match key.code {
                            KeyCode::Esc => {
                                // Go back to entity type selection or clear filter
                                if !app.search_query.is_empty() {
                                    app.search_query.clear();
                                    app.apply_filter();
                                } else {
                                    app.input_mode = InputMode::SelectingEntityType { selected: app.current_type_index };
                                }
                            }
                            KeyCode::Char('q') => return Ok(()),
                            KeyCode::Char('/') => {
                                app.input_mode = InputMode::SearchInput;
                                app.current_input.clear();
                            }
                            KeyCode::Up | KeyCode::Char('k') => {
                                if app.selected_index > 0 {
                                    app.selected_index -= 1;
                                }
                            }
                            KeyCode::Down | KeyCode::Char('j') => {
                                let max = app.current_page_entities().len();
                                if app.selected_index + 1 < max {
                                    app.selected_index += 1;
                                }
                            }
                            KeyCode::Left | KeyCode::Char('h') => {
                                app.prev_page();
                            }
                            KeyCode::Right | KeyCode::Char('l') => {
                                app.next_page();
                            }
                            KeyCode::Enter => {
                                if !app.current_page_entities().is_empty() {
                                    app.input_mode = InputMode::ViewingEntity { index: app.selected_index };
                                }
                            }
                            _ => {}
                        }
                    }
                    InputMode::ViewingEntity { index } => {
                        let _index = *index;
                        match key.code {
                            KeyCode::Esc | KeyCode::Backspace => {
                                app.input_mode = InputMode::BrowsingEntities;
                            }
                            KeyCode::Char('q') => return Ok(()),
                            // Quick commands
                            KeyCode::Char('u') => {
                                // Update node
                                if let Some(entity) = app.get_current_entity() {
                                    if let (Some(id), Some(title), Some(body)) = (
                                        App::get_entity_field(entity, "id"),
                                        App::get_entity_field(entity, "title"),
                                        App::get_entity_field(entity, "body"),
                                    ) {
                                        app.start_command_with_prefill("update_node", vec![
                                            ("id", id),
                                            ("title", title),
                                            ("body", body),
                                        ]);
                                    }
                                }
                            }
                            KeyCode::Char('d') => {
                                // Delete node
                                if let Some(entity) = app.get_current_entity() {
                                    if let Some(id) = App::get_entity_field(entity, "id") {
                                        app.start_command_with_prefill("delete_node", vec![("id", id)]);
                                    }
                                }
                            }
                            KeyCode::Char('c') => {
                                // Add comment to this node
                                if let Some(entity) = app.get_current_entity() {
                                    if let Some(id) = App::get_entity_field(entity, "id") {
                                        app.start_command_with_prefill("create_comment", vec![("parent_id", id)]);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    InputMode::SelectingCommand { selected } => {
                        let selected = *selected;
                        match key.code {
                            KeyCode::Esc => app.cancel_input(),
                            KeyCode::Up | KeyCode::Char('k') => {
                                let new_sel = if selected == 0 { COMMANDS.len() - 1 } else { selected - 1 };
                                app.input_mode = InputMode::SelectingCommand { selected: new_sel };
                                app.command_list_state.select(Some(new_sel));
                            }
                            KeyCode::Down | KeyCode::Char('j') => {
                                let new_sel = (selected + 1) % COMMANDS.len();
                                app.input_mode = InputMode::SelectingCommand { selected: new_sel };
                                app.command_list_state.select(Some(new_sel));
                            }
                            KeyCode::Enter => {
                                app.start_filling_command(selected);
                            }
                            _ => {}
                        }
                    }
                    InputMode::FillingField { cmd_idx, field_idx, ref values } => {
                        let cmd_idx = *cmd_idx;
                        let field_idx = *field_idx;
                        let values = values.clone();
                        match key.code {
                            KeyCode::Esc => app.cancel_input(),
                            KeyCode::Enter => app.advance_field(),
                            KeyCode::Backspace => { app.current_input.pop(); }
                            KeyCode::Tab => {
                                // If this is a UUID field, open node selector
                                let field_name = COMMANDS.get(cmd_idx)
                                    .and_then(|c| c.fields.get(field_idx))
                                    .copied()
                                    .unwrap_or("");
                                if App::is_uuid_field(field_name) {
                                    app.input_mode = InputMode::SelectingNodeForField {
                                        cmd_idx,
                                        field_idx,
                                        values,
                                        search: String::new(),
                                        selected: 0,
                                    };
                                }
                            }
                            KeyCode::Char(c) => app.current_input.push(c),
                            _ => {}
                        }
                    }
                    InputMode::SearchInput => {
                        match key.code {
                            KeyCode::Esc => {
                                app.input_mode = InputMode::BrowsingEntities;
                                app.current_input.clear();
                                app.search_query.clear();
                                app.apply_filter();
                            }
                            KeyCode::Enter => {
                                app.search_query = app.current_input.clone();
                                app.apply_filter();
                                app.input_mode = InputMode::BrowsingEntities;
                            }
                            KeyCode::Backspace => { app.current_input.pop(); }
                            KeyCode::Char(c) => app.current_input.push(c),
                            _ => {}
                        }
                    }
                    InputMode::SelectingNodeForField { cmd_idx, field_idx, ref values, ref search, selected } => {
                        let cmd_idx = *cmd_idx;
                        let field_idx = *field_idx;
                        let values = values.clone();
                        let mut search = search.clone();
                        let mut selected = *selected;

                        // Filter entities by search
                        let matching: Vec<&Value> = app.cached_entities.iter()
                            .filter(|e| {
                                if search.is_empty() {
                                    return true;
                                }
                                let search_lower = search.to_lowercase();
                                if let Some(title) = e.get("title").and_then(|v| v.as_str()) {
                                    return title.to_lowercase().contains(&search_lower);
                                }
                                false
                            })
                            .collect();
                        let max_idx = matching.len().saturating_sub(1);

                        match key.code {
                            KeyCode::Esc => {
                                // Go back to filling field
                                app.input_mode = InputMode::FillingField { cmd_idx, field_idx, values };
                            }
                            KeyCode::Up | KeyCode::Char('k') => {
                                selected = selected.saturating_sub(1);
                                app.input_mode = InputMode::SelectingNodeForField { cmd_idx, field_idx, values, search, selected };
                            }
                            KeyCode::Down | KeyCode::Char('j') => {
                                selected = (selected + 1).min(max_idx);
                                app.input_mode = InputMode::SelectingNodeForField { cmd_idx, field_idx, values, search, selected };
                            }
                            KeyCode::Enter => {
                                // Select the entity and fill the field
                                if let Some(entity) = matching.get(selected) {
                                    if let Some(id) = App::get_entity_field(entity, "id") {
                                        app.current_input = id;
                                        app.input_mode = InputMode::FillingField { cmd_idx, field_idx, values };
                                        app.advance_field();
                                    }
                                }
                            }
                            KeyCode::Backspace => {
                                search.pop();
                                app.input_mode = InputMode::SelectingNodeForField { cmd_idx, field_idx, values, search, selected: 0 };
                            }
                            KeyCode::Char(c) => {
                                search.push(c);
                                app.input_mode = InputMode::SelectingNodeForField { cmd_idx, field_idx, values, search, selected: 0 };
                            }
                            _ => {}
                        }
                    }
                }
            }
        }

        // Run stress test batches if active
        if app.is_stress_test_running() {
            app.run_stress_test_batch();
            // Refresh data more frequently during stress test to see metrics
            if app.client.is_connected() {
                app.refresh_data();
            }
        }

        // Periodic refresh
        if last_refresh.elapsed() > tick_rate {
            if app.client.is_connected() || app.client.connect() {
                app.refresh_data();
            }
            last_refresh = std::time::Instant::now();
        }
    }
}

fn ui(f: &mut Frame, app: &App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Stats bar
            Constraint::Length(3), // Tabs
            Constraint::Min(10),   // Main content
            Constraint::Length(3), // Status bar / input
        ])
        .split(f.area());

    // Stats bar
    render_stats(f, app, chunks[0]);

    // Tabs
    let titles = vec!["1:Events", "2:Data", "3:Commands", "4:Metrics", "5:Help"];
    let tabs = Tabs::new(titles)
        .select(app.active_panel.index())
        .style(Style::default().fg(Color::White))
        .highlight_style(Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD))
        .block(Block::default().borders(Borders::ALL));
    f.render_widget(tabs, chunks[1]);

    // Main content based on active panel
    match app.active_panel {
        Panel::Events => render_events(f, app, chunks[2]),
        Panel::Data => render_data(f, app, chunks[2]),
        Panel::Commands => render_commands(f, app, chunks[2]),
        Panel::Metrics => render_metrics(f, app, chunks[2]),
        Panel::Help => render_help(f, chunks[2]),
    }

    // Status bar / input
    render_status_or_input(f, app, chunks[3]);
}

fn render_stats(f: &mut Frame, app: &App, area: Rect) {
    let connected = if app.client.is_connected() { "Connected" } else { "Disconnected" };
    let conn_color = if app.client.is_connected() { Color::Green } else { Color::Red };

    let mut stats_text: Vec<Span> = vec![
        Span::styled(" Status: ", Style::default().fg(Color::DarkGray)),
        Span::styled(connected, Style::default().fg(conn_color).add_modifier(Modifier::BOLD)),
        Span::raw(" |"),
    ];

    if let Some(stats) = &app.cached_stats {
        stats_text.extend(vec![
            Span::styled(" Events: ", Style::default().fg(Color::DarkGray)),
            Span::styled(stats.event_position.to_string(), Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            Span::raw(" |"),
            Span::styled(" Nodes: ", Style::default().fg(Color::DarkGray)),
            Span::styled(stats.node_count.to_string(), Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            Span::raw(" |"),
        ]);
    }

    if let Some(metrics) = &app.cached_metrics {
        let eps = metrics.events_per_sec_x100 as f64 / 100.0;
        stats_text.extend(vec![
            Span::styled(" Uptime: ", Style::default().fg(Color::DarkGray)),
            Span::styled(metrics.uptime_display(), Style::default().fg(Color::Cyan)),
            Span::raw(" |"),
            Span::styled(" Mem: ", Style::default().fg(Color::DarkGray)),
            Span::styled(metrics.memory_display(), Style::default().fg(Color::Cyan)),
            Span::raw(" |"),
            Span::styled(" CPU%: ", Style::default().fg(Color::DarkGray)),
            Span::styled(metrics.cpu_display(), Style::default().fg(Color::Magenta)),
            Span::raw(" |"),
            Span::styled(" E/s: ", Style::default().fg(Color::DarkGray)),
            Span::styled(format!("{:.1}", eps), Style::default().fg(Color::Green)),
            Span::raw(" |"),
            Span::styled(" E/m: ", Style::default().fg(Color::DarkGray)),
            Span::styled(metrics.events_per_min.to_string(), Style::default().fg(Color::Green)),
        ]);
    }

    let stats_para = Paragraph::new(Line::from(stats_text))
        .block(Block::default().borders(Borders::ALL).title("Stats"));
    f.render_widget(stats_para, area);
}

fn render_events(f: &mut Frame, app: &App, area: Rect) {
    let items: Vec<ListItem> = app
        .cached_events
        .iter()
        .rev()
        .take(area.height as usize - 2)
        .map(|e| {
            let style = match e.event_type.as_str() {
                s if s.contains("created") || s.contains("added") => Style::default().fg(Color::Green),
                s if s.contains("deleted") => Style::default().fg(Color::Red),
                s if s.contains("updated") || s.contains("changed") || s.contains("set") => Style::default().fg(Color::Yellow),
                s if s.contains("published") => Style::default().fg(Color::Cyan),
                _ => Style::default(),
            };
            ListItem::new(format!(
                "[{}] {} @ {} v{}",
                e.global_position,
                e.event_type,
                &e.stream_id.to_string()[..8],
                e.stream_version
            ))
            .style(style)
        })
        .collect();

    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title("Events (newest first)"));
    f.render_widget(list, area);
}

fn render_data(f: &mut Frame, app: &App, area: Rect) {
    // Entity type selection screen
    if let InputMode::SelectingEntityType { selected } = &app.input_mode {
        if app.available_types.is_empty() {
            let no_types = Paragraph::new("No read model types found. Is the server running?")
                .style(Style::default().fg(Color::DarkGray))
                .block(Block::default().borders(Borders::ALL).title("Select Data Type"));
            f.render_widget(no_types, area);
            return;
        }

        let items: Vec<ListItem> = app
            .available_types
            .iter()
            .enumerate()
            .map(|(i, type_name)| {
                let is_selected = i == *selected;
                let prefix = if is_selected { "> " } else { "  " };
                let style = if is_selected {
                    Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                ListItem::new(format!("{}{}", prefix, type_name)).style(style)
            })
            .collect();

        let list = List::new(items)
            .block(Block::default().borders(Borders::ALL).title("Select Data Type (j/k to navigate, Enter to select)"));
        f.render_widget(list, area);
        return;
    }

    // Check if viewing expanded entity
    if let InputMode::ViewingEntity { index } = &app.input_mode {
        let page_entities = app.current_page_entities();
        if let Some(entity) = page_entities.get(*index) {
            render_entity_detail(f, app, entity, area);
            return;
        }
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(5)])
        .split(area);

    // Search bar with pagination info
    let search_style = match &app.input_mode {
        InputMode::SearchInput => Style::default().fg(Color::Yellow),
        _ => Style::default().fg(Color::DarkGray),
    };
    let search_text = match &app.input_mode {
        InputMode::SearchInput => format!("/{}_", app.current_input),
        _ if !app.search_query.is_empty() => format!("Filter: {}", app.search_query),
        _ => "/: search | j/k: navigate | h/l: page | Enter: view | Esc: back".to_string(),
    };
    let type_name = app.current_type().unwrap_or("unknown");
    let page_info = format!("Page {}/{}", app.current_page + 1, app.total_pages);
    let search = Paragraph::new(search_text)
        .style(search_style)
        .block(Block::default().borders(Borders::ALL).title(format!("{} - {} - {}", type_name, page_info, "Search")));
    f.render_widget(search, chunks[0]);

    // List with selection
    let visible_height = chunks[1].height.saturating_sub(2) as usize;
    let page_entities = app.current_page_entities();
    let scroll_offset = if app.selected_index >= visible_height {
        app.selected_index - visible_height + 1
    } else {
        0
    };

    let items: Vec<ListItem> = page_entities
        .iter()
        .enumerate()
        .skip(scroll_offset)
        .take(visible_height)
        .map(|(i, entity)| {
            let is_selected = i == app.selected_index;
            let prefix = if is_selected { "> " } else { "  " };
            let style = if is_selected {
                Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            let summary = App::entity_summary(entity);
            ListItem::new(format!("{}{}", prefix, summary)).style(style)
        })
        .collect();

    let total = app.filtered_entities.len();
    let title = format!(
        "{} ({} total) [{}]",
        type_name,
        total,
        app.selected_index + 1 + app.current_page * PAGE_SIZE
    );
    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(title));
    f.render_widget(list, chunks[1]);
}

fn render_entity_detail(f: &mut Frame, app: &App, entity: &Value, area: Rect) {
    let type_name = app.current_type().unwrap_or("Entity");
    let mut lines = vec![
        Line::from(Span::styled(
            format!("{} Details", type_name),
            Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];

    // Render all fields dynamically
    if let Some(obj) = entity.as_object() {
        // Sort keys for consistent display
        let mut keys: Vec<&String> = obj.keys().collect();
        keys.sort();

        for key in keys {
            if let Some(value) = obj.get(key) {
                let value_str = if value.is_string() {
                    value.as_str().unwrap().to_string()
                } else if value.is_boolean() {
                    value.as_bool().unwrap().to_string()
                } else if value.is_i64() {
                    // Format timestamps nicely
                    if key.contains("_at_ms") || key.contains("timestamp") {
                        let ms = value.as_i64().unwrap();
                        format!("{} ({})", ms, format_timestamp(ms))
                    } else {
                        value.as_i64().unwrap().to_string()
                    }
                } else if value.is_u64() {
                    value.as_u64().unwrap().to_string()
                } else if value.is_f64() {
                    format!("{:.2}", value.as_f64().unwrap())
                } else if value.is_object() {
                    // Pretty print nested objects (like kind)
                    serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
                } else {
                    value.to_string()
                };

                // Truncate if needed for display
                let display_value = if value_str.len() > 80 && !value.is_object() {
                    format!("{}...", &value_str[..77])
                } else {
                    value_str
                };

                let color = match key.as_str() {
                    "id" => Color::Cyan,
                    s if s.contains("_id") => Color::Magenta,
                    s if s.contains("_at_ms") => Color::Blue,
                    "title" | "body" => Color::White,
                    "deleted" => Color::Red,
                    "kind" => Color::Yellow,
                    _ => Color::Gray,
                };

                lines.push(Line::from(vec![
                    Span::styled(format!("{:15} ", key), Style::default().fg(Color::DarkGray)),
                    Span::styled(display_value, Style::default().fg(color)),
                ]));
            }
        }
    }

    // Add available commands
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled("Commands:", Style::default().fg(Color::Cyan))));
    lines.push(Line::from(vec![
        Span::styled("  u", Style::default().fg(Color::Yellow)),
        Span::styled(" - Update  ", Style::default().fg(Color::DarkGray)),
        Span::styled("d", Style::default().fg(Color::Yellow)),
        Span::styled(" - Delete  ", Style::default().fg(Color::DarkGray)),
        Span::styled("c", Style::default().fg(Color::Yellow)),
        Span::styled(" - Add comment", Style::default().fg(Color::DarkGray)),
    ]));
    lines.push(Line::from(Span::styled("  Esc - go back", Style::default().fg(Color::DarkGray))));

    let id_preview = entity
        .get("id")
        .and_then(|v| v.as_str())
        .map(|s| &s[..8.min(s.len())])
        .unwrap_or("?");
    let para = Paragraph::new(lines)
        .block(Block::default().borders(Borders::ALL).title(format!("{}: {}", type_name, id_preview)));
    f.render_widget(para, area);
}

fn render_commands(f: &mut Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Length(25), Constraint::Min(30)])
        .split(area);

    // Command list
    let cmd_items: Vec<ListItem> = COMMANDS
        .iter()
        .map(|c| {
            let style = if c.name.starts_with("search") || c.name.starts_with("nodes_by") {
                Style::default().fg(Color::Cyan)
            } else if c.name.starts_with("create") {
                Style::default().fg(Color::Green)
            } else if c.name.starts_with("delete") {
                Style::default().fg(Color::Red)
            } else if c.name.starts_with("set") || c.name.starts_with("update") {
                Style::default().fg(Color::Yellow)
            } else {
                Style::default()
            };
            ListItem::new(c.name).style(style)
        })
        .collect();

    let highlight_style = match &app.input_mode {
        InputMode::SelectingCommand { .. } => Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        _ => Style::default().fg(Color::DarkGray),
    };

    let cmd_list = List::new(cmd_items)
        .block(Block::default().borders(Borders::ALL).title("Commands"))
        .highlight_style(highlight_style)
        .highlight_symbol("> ");

    let mut state = app.command_list_state.clone();
    f.render_stateful_widget(cmd_list, chunks[0], &mut state);

    // Output / form
    let right_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(5), Constraint::Length(5)])
        .split(chunks[1]);

    // Command output
    let output_items: Vec<ListItem> = app
        .command_output
        .iter()
        .rev()
        .take(right_chunks[0].height as usize - 2)
        .map(|s| {
            let style = if s.starts_with('>') {
                Style::default().fg(Color::Cyan)
            } else if s.contains("Error") {
                Style::default().fg(Color::Red)
            } else if s.starts_with("OK") || s.starts_with("Found") {
                Style::default().fg(Color::Green)
            } else {
                Style::default()
            };
            ListItem::new(s.clone()).style(style)
        })
        .collect();

    let output_list = List::new(output_items)
        .block(Block::default().borders(Borders::ALL).title("Output"));
    f.render_widget(output_list, right_chunks[0]);

    // Form area (when filling fields)
    let form_content = match &app.input_mode {
        InputMode::FillingField { cmd_idx, field_idx, values } => {
            let cmd = &COMMANDS[*cmd_idx];
            let mut lines = vec![
                Line::from(Span::styled(
                    format!("Command: {}", cmd.name),
                    Style::default().fg(Color::Yellow),
                )),
            ];

            // Show already filled values
            for (field, val) in cmd.fields.iter().zip(values.iter()) {
                let display_val = if val.len() > 20 { format!("{}...", &val[..20]) } else { val.clone() };
                lines.push(Line::from(vec![
                    Span::styled(format!("  {}: ", field), Style::default().fg(Color::DarkGray)),
                    Span::styled(display_val, Style::default().fg(Color::Green)),
                ]));
            }

            // Show current field being edited
            if let Some(field) = cmd.fields.get(*field_idx) {
                let is_uuid = App::is_uuid_field(field);
                let hint = if is_uuid { " (Tab: select)" } else { "" };
                lines.push(Line::from(vec![
                    Span::styled(format!("  {}: ", field), Style::default().fg(Color::White)),
                    Span::styled(format!("{}_", app.current_input), Style::default().fg(Color::Yellow)),
                    Span::styled(hint, Style::default().fg(Color::DarkGray)),
                ]));
            }

            lines
        }
        InputMode::SelectingNodeForField { search, selected, .. } => {
            let matching: Vec<&Value> = app.cached_entities.iter()
                .filter(|e| {
                    if search.is_empty() { return true; }
                    let search_lower = search.to_lowercase();
                    e.get("title").and_then(|v| v.as_str())
                        .map(|t| t.to_lowercase().contains(&search_lower))
                        .unwrap_or(false)
                })
                .collect();

            let mut lines = vec![
                Line::from(Span::styled("Select Entity (type to filter)", Style::default().fg(Color::Yellow))),
                Line::from(vec![
                    Span::styled("  Search: ", Style::default().fg(Color::DarkGray)),
                    Span::styled(format!("{}_", search), Style::default().fg(Color::Cyan)),
                ]),
            ];

            for (i, entity) in matching.iter().take(5).enumerate() {
                let prefix = if i == *selected { "> " } else { "  " };
                let style = if i == *selected {
                    Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                };
                let summary = App::entity_summary(entity);
                lines.push(Line::from(Span::styled(
                    format!("{}{}", prefix, summary),
                    style,
                )));
            }

            if matching.is_empty() {
                lines.push(Line::from(Span::styled("  No matching entities", Style::default().fg(Color::DarkGray))));
            }

            lines
        }
        InputMode::SelectingCommand { selected } => {
            let cmd = &COMMANDS[*selected];
            vec![
                Line::from(Span::styled("Select command and press Enter", Style::default().fg(Color::DarkGray))),
                Line::from(Span::styled(format!("Fields: {}", cmd.fields.join(", ")), Style::default().fg(Color::DarkGray))),
            ]
        }
        _ => {
            vec![Line::from(Span::styled("Press 'c' or Enter to start a command", Style::default().fg(Color::DarkGray)))]
        }
    };

    let form = Paragraph::new(form_content)
        .block(Block::default().borders(Borders::ALL).title("Form"));
    f.render_widget(form, right_chunks[1]);
}

fn render_metrics(f: &mut Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Memory gauge
            Constraint::Length(3), // CPU gauge
            Constraint::Length(5), // Request counters
            Constraint::Length(6), // Event counters
            Constraint::Min(3),    // Server info
        ])
        .split(area);

    if let Some(m) = &app.cached_metrics {
        // Memory gauge (assume max ~1GB for display)
        let mem_mb = m.memory_bytes as f64 / (1024.0 * 1024.0);
        let mem_pct = (mem_mb / 1024.0 * 100.0).min(100.0) as u16;
        let mem_gauge = Gauge::default()
            .block(Block::default().borders(Borders::ALL).title("Memory (RSS)"))
            .gauge_style(Style::default().fg(Color::Cyan))
            .percent(mem_pct)
            .label(format!("{:.1} MB", mem_mb));
        f.render_widget(mem_gauge, chunks[0]);

        // CPU gauge
        let cpu_pct = (m.cpu_usage_x100 as f64 / 100.0).min(100.0) as u16;
        let cpu_gauge = Gauge::default()
            .block(Block::default().borders(Borders::ALL).title("CPU Usage"))
            .gauge_style(Style::default().fg(Color::Magenta))
            .percent(cpu_pct)
            .label(m.cpu_display());
        f.render_widget(cpu_gauge, chunks[1]);

        // Request counters
        let req_text = vec![
            Line::from(vec![
                Span::styled("  HTTP Requests:   ", Style::default().fg(Color::DarkGray)),
                Span::styled(m.http_requests.to_string(), Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
            ]),
            Line::from(vec![
                Span::styled("  Socket Requests: ", Style::default().fg(Color::DarkGray)),
                Span::styled(m.socket_requests.to_string(), Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
            ]),
            Line::from(vec![
                Span::styled("  Total Requests:  ", Style::default().fg(Color::DarkGray)),
                Span::styled((m.http_requests + m.socket_requests).to_string(), Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
            ]),
        ];
        let req_para = Paragraph::new(req_text)
            .block(Block::default().borders(Borders::ALL).title("Requests"));
        f.render_widget(req_para, chunks[2]);

        // Event counters
        let eps = m.events_per_sec_x100 as f64 / 100.0;
        let evt_text = vec![
            Line::from(vec![
                Span::styled("  Events Appended: ", Style::default().fg(Color::DarkGray)),
                Span::styled(m.events_appended.to_string(), Style::default().fg(Color::Green).add_modifier(Modifier::BOLD)),
            ]),
            Line::from(vec![
                Span::styled("  Commands Exec:   ", Style::default().fg(Color::DarkGray)),
                Span::styled(m.commands_executed.to_string(), Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD)),
            ]),
            Line::from(vec![
                Span::styled("  Events/sec:      ", Style::default().fg(Color::DarkGray)),
                Span::styled(format!("{:.2}", eps), Style::default().fg(Color::Magenta).add_modifier(Modifier::BOLD)),
            ]),
            Line::from(vec![
                Span::styled("  Events/min:      ", Style::default().fg(Color::DarkGray)),
                Span::styled(m.events_per_min.to_string(), Style::default().fg(Color::Magenta).add_modifier(Modifier::BOLD)),
            ]),
        ];
        let evt_para = Paragraph::new(evt_text)
            .block(Block::default().borders(Borders::ALL).title("Events"));
        f.render_widget(evt_para, chunks[3]);

        // Server info
        let info_text = vec![
            Line::from(vec![
                Span::styled("  Uptime:          ", Style::default().fg(Color::DarkGray)),
                Span::styled(m.uptime_display(), Style::default().fg(Color::Cyan)),
            ]),
            Line::from(vec![
                Span::styled("  Queries Exec:    ", Style::default().fg(Color::DarkGray)),
                Span::styled(m.queries_executed.to_string(), Style::default().fg(Color::Blue).add_modifier(Modifier::BOLD)),
            ]),
        ];
        let info_para = Paragraph::new(info_text)
            .block(Block::default().borders(Borders::ALL).title("Server"));
        f.render_widget(info_para, chunks[4]);
    } else {
        let no_data = Paragraph::new("No metrics data available. Is the server running?")
            .style(Style::default().fg(Color::DarkGray))
            .block(Block::default().borders(Borders::ALL).title("Metrics"));
        f.render_widget(no_data, area);
    }
}

fn render_help(f: &mut Frame, area: Rect) {
    let help_text = vec![
        Line::from(Span::styled("Dashboard Help", Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD))),
        Line::from(""),
        Line::from(Span::styled("Navigation:", Style::default().fg(Color::Cyan))),
        Line::from("  1-5       Jump to panel"),
        Line::from("  r         Refresh data"),
        Line::from("  q         Quit"),
        Line::from(""),
        Line::from(Span::styled("Data Panel:", Style::default().fg(Color::Cyan))),
        Line::from("  1. Select data type (dynamically discovered)"),
        Line::from("  2. Browse list with j/k, h/l for pages"),
        Line::from("  3. / to search (filters all text fields)"),
        Line::from("  4. Enter to view details, Esc to go back"),
        Line::from(""),
        Line::from(Span::styled("Node Commands (in detail view):", Style::default().fg(Color::Cyan))),
        Line::from("  c - Add comment (links to this node)"),
        Line::from("  u - Update | d - Delete"),
        Line::from(""),
        Line::from(Span::styled("Commands Panel:", Style::default().fg(Color::Cyan))),
        Line::from("  Tab - Select node for UUID field"),
        Line::from("  'me' or '_' - Random UUID"),
        Line::from(""),
        Line::from(Span::styled("Node Types:", Style::default().fg(Color::Cyan))),
        Line::from("  Note, Task, BlogPost, Project, Comment"),
    ];

    let help = Paragraph::new(help_text)
        .block(Block::default().borders(Borders::ALL).title("Help"));
    f.render_widget(help, area);
}

fn render_status_or_input(f: &mut Frame, app: &App, area: Rect) {
    let (content, title) = match &app.input_mode {
        InputMode::FillingField { cmd_idx, field_idx, .. } => {
            let field = app.get_current_field_name().unwrap_or("?");
            let cmd = app.get_current_command_name().unwrap_or("?");
            let is_uuid = COMMANDS.get(*cmd_idx)
                .and_then(|c| c.fields.get(*field_idx))
                .map(|f| App::is_uuid_field(f))
                .unwrap_or(false);
            let hint = if is_uuid { " | Tab: select entity" } else { "" };
            (
                format!("Enter {}: {}_ (Esc to cancel{})", field, app.current_input, hint),
                format!("{} > {}", cmd, field),
            )
        }
        InputMode::SelectingCommand { .. } => {
            ("Up/Down to select, Enter to confirm, Esc to cancel".to_string(), "Select Command".to_string())
        }
        InputMode::SearchInput => {
            ("Enter search query, then press Enter (Esc to cancel)".to_string(), "Search".to_string())
        }
        InputMode::ViewingEntity { .. } => {
            ("u: update | d: delete | c: add comment | Esc: back".to_string(), "Node View".to_string())
        }
        InputMode::SelectingNodeForField { .. } => {
            ("j/k: navigate | Enter: select | type to filter | Esc: cancel".to_string(), "Select Entity".to_string())
        }
        InputMode::SelectingEntityType { .. } => {
            ("j/k: navigate | Enter: select | Esc: back | q: quit".to_string(), "Select Data Type".to_string())
        }
        InputMode::BrowsingEntities => {
            let page_hint = format!("Page {}/{}", app.current_page + 1, app.total_pages);
            let hint = if !app.search_query.is_empty() {
                format!("j/k: nav | h/l: page ({}) | Enter: view | Esc: clear filter", page_hint)
            } else {
                format!("j/k: nav | h/l: page ({}) | /: search | Enter: view | Esc: back", page_hint)
            };
            (hint, app.current_type().unwrap_or("Data").to_string())
        }
        InputMode::Normal => {
            let help = match app.active_panel {
                Panel::Commands => "c/Enter: command | r: refresh | q: quit",
                Panel::Data => "Enter to browse data | q: quit",
                _ => "Tab: switch panel | r: refresh | q: quit",
            };
            (help.to_string(), "Status".to_string())
        }
    };

    let style = match &app.input_mode {
        InputMode::Normal => Style::default().fg(Color::DarkGray),
        _ => Style::default().fg(Color::Yellow),
    };

    let status = Paragraph::new(content)
        .style(style)
        .block(Block::default().borders(Borders::ALL).title(title));
    f.render_widget(status, area);
}

fn format_timestamp(ms: i64) -> String {
    if ms == 0 {
        return "N/A".to_string();
    }
    // Simple relative time formatting
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let diff_secs = (now_ms - ms) / 1000;

    if diff_secs < 60 {
        format!("{}s ago", diff_secs)
    } else if diff_secs < 3600 {
        format!("{}m ago", diff_secs / 60)
    } else if diff_secs < 86400 {
        format!("{}h ago", diff_secs / 3600)
    } else {
        format!("{}d ago", diff_secs / 86400)
    }
}
