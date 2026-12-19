//! Performance metrics (features R-1 resource usage, R-2 frame rate).

use std::time::Instant;

/// Resident memory (RSS) of the current process in bytes, if readable (Linux).
pub fn rss_bytes() -> Option<u64> {
  // /proc/self/statm: "size resident shared text lib data dt" in pages.
  let text = std::fs::read_to_string("/proc/self/statm").ok()?;
  let resident_pages: u64 = text.split_whitespace().nth(1)?.parse().ok()?;
  let page_size = 4096u64;
  Some(resident_pages * page_size)
}

/// Memory readout in megabytes.
pub fn rss_mb() -> Option<f64> {
  rss_bytes().map(|b| b as f64 / (1024.0 * 1024.0))
}

/// Whether the RSS is within the R-1 idle memory budget (< 150MB).
pub fn within_memory_budget() -> Option<bool> {
  rss_mb().map(|mb| mb < 150.0)
}

/// A frame-time trace for R-2: collects per-frame durations and checks that
/// the animation sustains ≥ 60fps (16.67ms per frame).
#[derive(Debug, Default, Clone)]
pub struct FrameTrace {
  samples_ms: Vec<f64>,
}

impl FrameTrace {
  pub fn new() -> Self {
    Self::default()
  }

  /// Time a closure as one frame.
  pub fn time_frame<T>(&mut self, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = f();
    self.samples_ms.push(start.elapsed().as_secs_f64() * 1000.0);
    out
  }

  pub fn samples(&self) -> &[f64] {
    &self.samples_ms
  }

  /// Whether every frame stayed within the 60fps budget (16.67ms).
  pub fn sustains_60fps(&self) -> bool {
    self.samples_ms.iter().all(|ms| *ms <= 1000.0 / 60.0)
  }

  /// Worst (max) frame time in milliseconds.
  pub fn worst_ms(&self) -> f64 {
    self.samples_ms.iter().copied().fold(0.0_f64, f64::max)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn frame_trace_reports_worst_and_sustains() {
    let mut trace = FrameTrace::new();
    for _ in 0..100 {
      trace.time_frame(|| {
        // Simulate a trivial animation frame computation.
        let _ = (0..64).map(|i| (i as f64) * 1.01).sum::<f64>();
      });
    }
    assert!(trace.sustains_60fps());
    assert!(trace.worst_ms() <= 1000.0 / 60.0);
    assert_eq!(trace.samples().len(), 100);
  }

  #[test]
  fn frame_trace_detects_slow_frame() {
    let mut trace = FrameTrace::new();
    trace.samples_ms.push(5.0);
    trace.samples_ms.push(40.0); // over budget
    assert!(!trace.sustains_60fps());
    assert_eq!(trace.worst_ms(), 40.0);
  }

  #[test]
  fn memory_reading_is_sane() {
    if let Some(mb) = rss_mb() {
      assert!(mb > 0.0);
      assert!(mb < 150.0, "idle memory should be under 150MB, got {mb}");
    }
  }
}
