//! Error recovery helpers (feature R-4).
//!
//! A failing backend call or plugin must never terminate the dock. These
//! helpers run fallible/possibly-panicking work as non-fatal operations,
//! logging failures instead of propagating them.

use std::sync::Mutex;

/// Error counters for observing failures without crashing (R-4).
#[derive(Debug, Default)]
pub struct ErrorStats {
  inner: Mutex<ErrorCounters>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ErrorCounters {
  pub backend_errors: u64,
  pub plugin_errors: u64,
  pub recovered_panics: u64,
}

impl ErrorStats {
  pub fn new() -> Self {
    Self::default()
  }

  pub fn record_backend_error(&self) {
    self.inner.lock().unwrap().backend_errors += 1;
  }

  pub fn record_plugin_error(&self) {
    self.inner.lock().unwrap().plugin_errors += 1;
  }

  pub fn record_recovered_panic(&self) {
    self.inner.lock().unwrap().recovered_panics += 1;
  }

  pub fn snapshot(&self) -> ErrorCounters {
    *self.inner.lock().unwrap()
  }
}

/// Run a possibly-panicking closure, recovering from the panic and returning
/// `None` (R-4: a panic in backend/plugin code must not terminate the dock).
pub fn recover<T>(f: impl FnOnce() -> T) -> Option<T> {
  std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}

/// Run a fallible operation, returning its result or logging the error and
/// returning `None` (never propagating).
pub fn non_fatal<T, E: std::fmt::Display>(f: impl FnOnce() -> Result<T, E>) -> Option<T> {
  match f() {
    Ok(v) => Some(v),
    Err(e) => {
      tracing::warn!(error = %e, "non-fatal operation failed");
      None
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn recover_catches_panics() {
    let ok = recover(|| 42);
    assert_eq!(ok, Some(42));
    let panicked = recover(|| -> i32 { panic!("boom") });
    assert_eq!(panicked, None);
  }

  #[test]
  fn non_fatal_logs_and_returns_none_on_error() {
    assert_eq!(non_fatal(|| Ok::<_, &str>(7)), Some(7));
    assert_eq!(non_fatal(|| Err::<u32, _>("nope")), None);
  }

  #[test]
  fn error_stats_count_failures() {
    let stats = ErrorStats::new();
    stats.record_backend_error();
    stats.record_backend_error();
    stats.record_plugin_error();
    stats.record_recovered_panic();
    let c = stats.snapshot();
    assert_eq!(c.backend_errors, 2);
    assert_eq!(c.plugin_errors, 1);
    assert_eq!(c.recovered_panics, 1);
  }
}
