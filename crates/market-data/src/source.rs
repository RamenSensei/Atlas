//! `MarketDataSource` trait.
//!
//! Implemented by every adapter (WebSocket clients, file replayers, synthetic
//! generators). Downstream consumers depend on the trait, not the concrete
//! source. `async_trait` is used so the trait remains dyn-compatible.

use async_trait::async_trait;

use crate::error::MarketDataError;
use crate::event::MarketEvent;

/// Source of [`MarketEvent`]s.
///
/// Implementations are responsible for connecting to the venue (or opening
/// the replay), decoding messages, detecting gaps and heartbeat loss, and
/// returning `None` when the stream ends.
#[async_trait]
pub trait MarketDataSource: Send {
    /// Returns the next event.
    ///
    /// Blocks until an event is ready, the stream ends (`None`), or an error
    /// occurs (`Some(Err(_))`).
    async fn next_event(&mut self) -> Option<Result<MarketEvent, MarketDataError>>;

    /// Returns the venue identifier for routing purposes.
    fn venue(&self) -> crate::event::VenueId;
}
