//! Magnification and animation model for the dock (feature C-8).
//!
//! All math is pure and time-based so it can run at a steady 60fps:
//! - `ease_out_cubic` for open/close transitions.
//! - `magnify_sizes` computes per-icon scale factors for the hovered icon and
//!   its neighbours (a falloff across a configurable range).
//! - `Animation<T>` interpolates a value over a duration.

/// Frame duration at 60fps, in milliseconds.
pub const FRAME_MS: f64 = 1000.0 / 60.0;

/// Ease-out cubic `t` in `0..=1` → `0..=1`.
pub fn ease_out_cubic(t: f64) -> f64 {
  let t = t.clamp(0.0, 1.0);
  let inv = 1.0 - t;
  1.0 - inv * inv * inv
}

/// Ease-in-out (smoothstep) for magnify transitions.
pub fn smoothstep(t: f64) -> f64 {
  let t = t.clamp(0.0, 1.0);
  t * t * (3.0 - 2.0 * t)
}

/// A time-advancing value with easing.
#[derive(Debug, Clone)]
pub struct Animation {
  /// Current value.
  pub value: f64,
  /// Target value the animation is heading toward.
  pub target: f64,
  /// Duration in milliseconds for a full transition.
  pub duration_ms: f64,
  /// Progress 0..=1 from the start value to the target.
  progress: f64,
  /// The value at the start of the current transition.
  start: f64,
}

impl Animation {
  pub fn new(initial: f64, duration_ms: f64) -> Self {
    Self {
      value: initial,
      target: initial,
      duration_ms,
      progress: 1.0,
      start: initial,
    }
  }

  /// Set a new target; restarts the transition from the current value.
  pub fn set_target(&mut self, target: f64) {
    if (target - self.target).abs() > f64::EPSILON {
      self.start = self.value;
      self.target = target;
      self.progress = 0.0;
    }
  }

  /// Advance by `delta_ms`. Returns `true` while still animating.
  pub fn advance(&mut self, delta_ms: f64) -> bool {
    if self.progress >= 1.0 {
      return false;
    }
    let step = if self.duration_ms > 0.0 {
      delta_ms / self.duration_ms
    } else {
      1.0
    };
    self.progress = (self.progress + step).clamp(0.0, 1.0);
    let eased = ease_out_cubic(self.progress);
    self.value = self.start + (self.target - self.start) * eased;
    self.progress < 1.0
  }

  pub fn is_animating(&self) -> bool {
    self.progress < 1.0
  }
}

/// Direction of a minimize animation (N-4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MinimizeDir {
  /// Window shrinking into its dock item.
  Minimize,
  /// Window restoring out of its dock item.
  Restore,
}

/// A minimize/unminimize animation (N-4).
#[derive(Debug, Clone)]
pub struct MinimizeAnim {
  /// The window being animated, if any.
  pub window: Option<u64>,
  /// Direction of the current animation.
  pub dir: MinimizeDir,
  /// Progress 0..=1 (0 = start, 1 = finished).
  pub progress: f64,
  /// Duration in milliseconds.
  pub duration_ms: f64,
}

impl MinimizeAnim {
  pub fn new(duration_ms: f64) -> Self {
    Self {
      window: None,
      dir: MinimizeDir::Minimize,
      progress: 1.0,
      duration_ms,
    }
  }

  /// Start the minimize animation for a window.
  pub fn start_minimize(&mut self, window: u64) {
    self.window = Some(window);
    self.dir = MinimizeDir::Minimize;
    self.progress = 0.0;
  }

  /// Start the restore animation for a window.
  pub fn start_restore(&mut self, window: u64) {
    self.window = Some(window);
    self.dir = MinimizeDir::Restore;
    self.progress = 0.0;
  }

  /// Advance by `delta_ms`; returns `true` while still animating.
  pub fn advance(&mut self, delta_ms: f64) -> bool {
    if self.progress >= 1.0 {
      return false;
    }
    let step = if self.duration_ms > 0.0 {
      delta_ms / self.duration_ms
    } else {
      1.0
    };
    self.progress = (self.progress + step).clamp(0.0, 1.0);
    self.progress < 1.0
  }

  pub fn is_animating(&self) -> bool {
    self.progress < 1.0 && self.window.is_some()
  }

  /// The eased progress (0..=1) for rendering.
  pub fn eased(&self) -> f64 {
    ease_out_cubic(self.progress)
  }
}

/// Magnification parameters for the dock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MagnifyConfig {
  /// Normal icon size in pixels.
  pub base_size: f64,
  /// Maximum icon size when fully hovered.
  pub max_size: f64,
  /// How many neighbours on each side are affected.
  pub range: usize,
}

impl Default for MagnifyConfig {
  fn default() -> Self {
    Self {
      base_size: 48.0,
      max_size: 96.0,
      range: 2,
    }
  }
}

/// Compute the pixel size of each icon given the hovered index (if any).
///
/// The hovered icon reaches `max_size`; neighbours fall off smoothly with
/// distance, matching the classic dock magnification.
pub fn magnify_sizes(count: usize, hovered: Option<usize>, cfg: MagnifyConfig) -> Vec<f64> {
  magnify_sizes_with_amount(count, hovered, cfg, 1.0)
}

/// Like `magnify_sizes` but scaled by `amount` in `0..=1`, so an animation can
/// ease the magnification in/out (0 = all base size, 1 = full magnification).
pub fn magnify_sizes_with_amount(
  count: usize,
  hovered: Option<usize>,
  cfg: MagnifyConfig,
  amount: f64,
) -> Vec<f64> {
  let amount = amount.clamp(0.0, 1.0);
  let mut sizes = vec![cfg.base_size; count];
  let Some(h) = hovered else {
    return sizes;
  };
  for (i, size) in sizes.iter_mut().enumerate() {
    let dist = i.abs_diff(h);
    if dist > cfg.range {
      continue;
    }
    // 1.0 at the hovered icon, tapering to 0 at range+1.
    let factor = 1.0 - (dist as f64) / ((cfg.range + 1) as f64);
    let factor = smoothstep(factor) * amount;
    *size = cfg.base_size + (cfg.max_size - cfg.base_size) * factor;
  }
  sizes
}

/// Whether a given index is magnified above the base size.
pub fn is_magnified(sizes: &[f64], index: usize, cfg: MagnifyConfig) -> bool {
  sizes.get(index).is_some_and(|s| *s > cfg.base_size + 0.01)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn hovered_icon_is_largest_and_neighbours_taper() {
    let cfg = MagnifyConfig::default();
    let sizes = magnify_sizes(5, Some(2), cfg);
    assert_eq!(sizes.len(), 5);
    // Hovered icon at max.
    assert!((sizes[2] - cfg.max_size).abs() < 1e-6);
    // Neighbours are larger than base but smaller than the hovered icon.
    assert!(sizes[1] > cfg.base_size && sizes[1] < cfg.max_size);
    assert!(sizes[3] > cfg.base_size && sizes[3] < cfg.max_size);
    assert!((sizes[1] - sizes[3]).abs() < 1e-6);
    // Closer neighbours are bigger than farther ones (index 0 is 2 away,
    // which is still within range=2, so it is magnified but smaller than 1).
    assert!(sizes[1] > sizes[0]);
    assert!(sizes[0] > cfg.base_size);
  }

  #[test]
  fn out_of_range_icons_stay_at_base_size() {
    let cfg = MagnifyConfig {
      base_size: 48.0,
      max_size: 96.0,
      range: 1,
    };
    let sizes = magnify_sizes(5, Some(2), cfg);
    // Distance 2 (> range=1) is unaffected.
    assert!((sizes[0] - cfg.base_size).abs() < 1e-6);
    assert!((sizes[4] - cfg.base_size).abs() < 1e-6);
    assert!(sizes[1] > cfg.base_size);
    assert!((sizes[2] - cfg.max_size).abs() < 1e-6);
  }

  #[test]
  fn magnify_amount_eases_the_effect() {
    let cfg = MagnifyConfig::default();
    let zero = magnify_sizes_with_amount(3, Some(1), cfg, 0.0);
    assert!(zero.iter().all(|s| (*s - cfg.base_size).abs() < 1e-6));
    let full = magnify_sizes_with_amount(3, Some(1), cfg, 1.0);
    assert!((full[1] - cfg.max_size).abs() < 1e-6);
    let half = magnify_sizes_with_amount(3, Some(1), cfg, 0.5);
    assert!(half[1] > cfg.base_size && half[1] < cfg.max_size);
  }

  #[test]
  fn no_hover_means_all_base_size() {
    let cfg = MagnifyConfig::default();
    let sizes = magnify_sizes(4, None, cfg);
    assert!(sizes.iter().all(|s| (*s - cfg.base_size).abs() < 1e-6));
  }

  #[test]
  fn magnification_at_edges_is_clamped() {
    let cfg = MagnifyConfig::default();
    let sizes = magnify_sizes(3, Some(0), cfg);
    assert!((sizes[0] - cfg.max_size).abs() < 1e-6);
    assert!(sizes[1] > cfg.base_size);
  }

  #[test]
  fn animation_reaches_target_over_duration() {
    let mut a = Animation::new(0.0, 150.0);
    a.set_target(1.0);
    assert!(a.is_animating());
    // Advance in 60fps frames; it should finish within one duration.
    let mut frames = 0;
    while a.advance(FRAME_MS) {
      frames += 1;
      assert!(frames < 1000);
    }
    assert!((a.value - 1.0).abs() < 1e-6);
    assert!(!a.is_animating());
  }

  #[test]
  fn easing_is_monotonic_and_bounded() {
    let mut prev = 0.0;
    for i in 0..=10 {
      let t = i as f64 / 10.0;
      let v = ease_out_cubic(t);
      assert!((0.0..=1.0).contains(&v));
      assert!(v >= prev);
      prev = v;
    }
    assert!((ease_out_cubic(0.0) - 0.0).abs() < 1e-9);
    assert!((ease_out_cubic(1.0) - 1.0).abs() < 1e-9);
  }

  #[test]
  fn minimize_and_restore_animations_progress() {
    let mut a = MinimizeAnim::new(200.0);
    assert!(!a.is_animating());
    a.start_minimize(42);
    assert!(a.is_animating());
    assert_eq!(a.dir, MinimizeDir::Minimize);
    assert!((a.progress - 0.0).abs() < 1e-9);
    // Runs for ~12 frames at 60fps (200ms).
    let mut frames = 0;
    while a.advance(FRAME_MS) {
      frames += 1;
      assert!(frames < 100);
    }
    assert!(!a.is_animating());
    assert!((a.progress - 1.0).abs() < 1e-9);

    a.start_restore(43);
    assert_eq!(a.dir, MinimizeDir::Restore);
    assert!(a.is_animating());
    a.advance(1000.0);
    assert!(!a.is_animating());
  }

  #[test]
  fn frame_computation_is_well_within_60fps_budget() {
    // The per-frame magnification work must be cheap enough to hit 60fps
    // (16.67ms budget). We check a generous upper bound for a large dock.
    let cfg = MagnifyConfig::default();
    let start = std::time::Instant::now();
    for _ in 0..1000 {
      let _ = magnify_sizes(64, Some(32), cfg);
    }
    let elapsed = start.elapsed();
    // 1000 frames of a 64-icon dock should take far less than 1000 * 16.67ms.
    assert!(
      elapsed.as_millis() < 500,
      "magnification too slow: {:?} for 1000 frames",
      elapsed
    );
  }
}
