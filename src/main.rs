use std::sync::Arc;

use axum::Router;
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use utoipa_swagger_ui::SwaggerUi;

use knute::app::{create_api_doc, node_routes, AppState};
use knute::domains::node::{LinkGraphProjector, NodeViewProjector};
use knute::infra::event_log::EventStore;
use knute::infra::metrics::Metrics;
use knute::infra::socket::run_socket_server;
use knute::infra::RocksDb;
use knute::projections::{run_projections, Projector};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize tracing
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "knute=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    // Open RocksDB with new column families
    let db = Arc::new(RocksDb::open("./data")?);
    tracing::info!("Opened RocksDB at ./data");

    // Create event store
    let event_store = Arc::new(EventStore::new(db.clone())?);
    tracing::info!(
        "Event store initialized at position {}",
        event_store.current_position()
    );

    // Build projectors
    let projectors: Vec<Box<dyn Projector>> = vec![
        Box::new(NodeViewProjector::new(db.clone())),
        Box::new(LinkGraphProjector::new(db.clone())),
    ];

    // Spawn projection runner
    let projection_event_store = event_store.clone();
    tokio::spawn(async move {
        run_projections(projection_event_store, projectors).await;
    });

    // Create metrics
    let metrics = Arc::new(Metrics::new());
    tracing::info!("Metrics initialized");

    // Build application state
    let app_state = AppState::new(event_store.clone(), db.clone(), metrics);

    // Start Unix socket server for dashboard
    let socket_state = app_state.clone();
    tokio::spawn(async move {
        run_socket_server("/tmp/knute.sock", socket_state).await;
    });

    // Build router
    let app = Router::new()
        .merge(SwaggerUi::new("/docs").url("/api-docs/openapi.json", create_api_doc()))
        .merge(node_routes())
        .with_state(app_state)
        .layer(TraceLayer::new_for_http());

    // Start HTTP server
    let listener = tokio::net::TcpListener::bind("0.0.0.0:5000").await?;
    tracing::info!("Listening on http://0.0.0.0:5000");
    tracing::info!("Swagger UI available at http://localhost:5000/docs");

    axum::serve(listener, app).await?;

    Ok(())
}
