// =============================================================================
// crates/observability/src/logging.rs — tracing subscriber setup
// -----------------------------------------------------------------------------
// Provides a single `init_tracing` entry point so every binary shares the same
// format (pretty on TTY, JSON otherwise) and the same `EnvFilter` semantics.
// =============================================================================

use tracing_subscriber::{
    fmt::{self, format::FmtSpan},
    prelude::*,
    EnvFilter,
};

use crate::error::ObservabilityError;

/// Initializes the global tracing subscriber.
///
/// `RUST_LOG` takes precedence; otherwise `default_level` is used.
/// Output format is pretty when stdout is a TTY and JSON otherwise (better for
/// log shippers such as Fluentd or Loki).
pub fn init_tracing(default_level: &str) -> Result<(), ObservabilityError> {
    let env_filter = EnvFilter::try_from_default_env()
        .or_else(|_| EnvFilter::try_new(default_level))
        .map_err(|e| ObservabilityError::Tracing(format!("env_filter: {e}")))?;

    let is_tty = std::io::IsTerminal::is_terminal(&std::io::stdout());

    if is_tty {
        let layer = fmt::layer()
            .with_target(true)
            .with_span_events(FmtSpan::CLOSE)
            .pretty();
        tracing_subscriber::registry()
            .with(env_filter)
            .with(layer)
            .try_init()
            .map_err(|e| ObservabilityError::Tracing(e.to_string()))?;
    } else {
        let layer = fmt::layer()
            .json()
            .with_target(true)
            .with_current_span(false)
            .with_span_list(false);
        tracing_subscriber::registry()
            .with(env_filter)
            .with(layer)
            .try_init()
            .map_err(|e| ObservabilityError::Tracing(e.to_string()))?;
    }
    Ok(())
}
