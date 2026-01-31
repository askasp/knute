use crate::infra::event_log::EventEnvelope;
use crate::infra::{DbResult, WriteBatch};

/// Trait for projectors that transform events into read models.
///
/// Projectors must be deterministic - given the same event, they must
/// produce the same changes to the read model.
pub trait Projector: Send + Sync {
    /// The unique name of this projector (used for checkpoint tracking).
    fn name(&self) -> &'static str;

    /// The version of this projector's logic.
    ///
    /// Bump this when the projection logic changes and a rebuild is needed.
    /// On startup, if the stored version doesn't match, the projector will
    /// replay from position 0.
    fn version(&self) -> u32 {
        1 // Default version
    }

    /// Handle a single event, adding any necessary changes to the batch.
    ///
    /// This method should be idempotent - processing the same event twice
    /// should produce the same result.
    fn handle(&self, event: &EventEnvelope, batch: &mut WriteBatch) -> DbResult<()>;
}
