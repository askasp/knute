use crate::infra::event_log::SharedEventStore;
use crate::infra::metrics::SharedMetrics;
use crate::infra::SharedDb;

#[derive(Clone)]
pub struct AppState {
    pub event_store: SharedEventStore,
    pub db: SharedDb,
    pub metrics: SharedMetrics,
}

impl AppState {
    pub fn new(event_store: SharedEventStore, db: SharedDb, metrics: SharedMetrics) -> Self {
        Self {
            event_store,
            db,
            metrics,
        }
    }
}
