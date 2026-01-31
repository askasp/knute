//! HTTP layer - OpenAPI documentation and router aggregation.
//!
//! Each domain provides its own router and OpenAPI spec. This module aggregates
//! them and provides the combined API documentation.

use utoipa::openapi::OpenApi;
use utoipa::OpenApi as _;

use crate::domains::node::NodeApiDoc;

// Re-export node routes for main.rs
pub use crate::domains::node::node_routes;

/// Creates the combined OpenAPI specification for the entire API.
///
/// This merges all domain-specific OpenAPI specs and adds top-level metadata.
pub fn create_api_doc() -> OpenApi {
    let mut doc = NodeApiDoc::openapi();

    // Update the info section with combined API metadata
    doc.info.title = "Rusted Backend API".to_string();
    doc.info.version = "1.0.0".to_string();
    doc.info.description = Some(
        "A unified node API built with CQRS (Command Query Responsibility Segregation) and Event Sourcing.\n\n\
        ## Architecture\n\n\
        This API follows the CQRS pattern:\n\n\
        - **Commands** (POST /nodes/commands): Write operations that validate business rules and emit domain events.\n\n\
        - **Queries** (GET): Read operations that fetch data from read models (projections).\n\n\
        ## Node Types\n\n\
        The unified Node model supports:\n\n\
        - **Note**: Simple notes with title and body\n\n\
        - **Task**: Tasks with status, due date, priority, and optional project assignment\n\n\
        - **BlogPost**: Blog posts with published status and slug\n\n\
        - **Project**: Projects with status (active, completed, archived)\n\n\
        - **Comment**: Comments linked to parent nodes\n\n\
        ## Wiki-Style Links\n\n\
        Nodes can reference other nodes using `[[uuid]]` syntax in the body. The system maintains a link graph for backlink queries.\n\n\
        ## Eventual Consistency\n\n\
        After a command is accepted, there may be a brief delay before changes appear in query results.\n\n\
        ## Authentication\n\n\
        All commands require the `x-user-id` header to identify the actor.".to_string()
    );

    doc
}
