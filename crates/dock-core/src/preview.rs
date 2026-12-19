//! Window previews for the dock (feature C-6, C-7).
//!
//! A preview is a thumbnail + title for a window, shown when hovering an app.
//! The thumbnail image bytes are produced by the platform backend; the core
//! only tracks which previews exist and the hover state.

use dock_platform::{Thumbnail, WindowId};

/// A single window preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
  pub window: WindowId,
  pub title: String,
  /// Captured thumbnail (raw RGBA) or `None` when capture was unavailable.
  pub thumbnail: Option<Thumbnail>,
}

/// Hover state for previews (C-6).
///
/// Tracks the currently hovered app and when the hover started, so the UI can
/// show previews within the 250ms budget.
#[derive(Debug, Clone, Default)]
pub struct HoverState {
  /// The app currently hovered, if any.
  pub app: Option<String>,
  /// Milliseconds since the hover began.
  pub elapsed_ms: u64,
}

/// Hover must reveal previews within this budget (C-6).
pub const PREVIEW_DELAY_MS: u64 = 250;

impl HoverState {
  /// Whether previews should be visible now (hovered and within budget).
  pub fn previews_due(&self) -> bool {
    self.app.is_some() && self.elapsed_ms >= PREVIEW_DELAY_MS
  }

  pub fn hover(&mut self, app: Option<String>) {
    if self.app != app {
      self.app = app;
      self.elapsed_ms = 0;
    }
  }

  pub fn advance(&mut self, delta_ms: u64) {
    if self.app.is_some() {
      self.elapsed_ms = self.elapsed_ms.saturating_add(delta_ms);
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn preview_carries_optional_thumbnail() {
    let p = Preview {
      window: 1,
      title: "t".into(),
      thumbnail: Some(Thumbnail {
        width: 1,
        height: 1,
        rgba: vec![255, 0, 0, 255],
      }),
    };
    assert!(p.thumbnail.is_some());
  }

  #[test]
  fn hover_reveals_previews_within_budget() {
    let mut hover = HoverState::default();
    assert!(!hover.previews_due());

    hover.hover(Some("firefox".into()));
    assert!(!hover.previews_due());
    hover.advance(200);
    assert!(!hover.previews_due());
    hover.advance(50); // 250ms total
    assert!(hover.previews_due());

    // Moving to another app resets the timer.
    hover.hover(Some("terminal".into()));
    assert_eq!(hover.elapsed_ms, 0);
    assert!(!hover.previews_due());

    // Leaving clears the hover.
    hover.hover(None);
    assert!(!hover.previews_due());
  }
}
