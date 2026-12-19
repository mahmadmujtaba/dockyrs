//! App-switcher model (feature N-3, "Alt-Tab" equivalent).
//!
//! Where the OS does not expose the dock into its own Alt-Tab flow, the dock
//! provides an equivalent switcher: an ordered list of windows the user cycles
//! through (most-recent first) and confirms to focus.

use dock_platform::WindowId;

/// A single entry in the switcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitcherEntry {
  pub window: WindowId,
  pub app: String,
  pub title: String,
}

/// The app-switcher state.
#[derive(Debug, Clone, Default)]
pub struct Switcher {
  /// Whether the switcher overlay is open.
  pub open: bool,
  /// The entries, ordered most-recent first.
  pub entries: Vec<SwitcherEntry>,
  /// Currently highlighted entry index.
  pub index: usize,
}

impl Switcher {
  pub fn new() -> Self {
    Self::default()
  }

  /// Open the switcher with the given window list (most-recent first).
  ///
  /// The highlight starts on the second entry (if there is one) so that a
  /// quick Alt-Tab lands on the previous window, as in typical switchers.
  pub fn open(&mut self, entries: Vec<SwitcherEntry>) {
    self.entries = entries;
    self.index = if self.entries.len() > 1 { 1 } else { 0 };
    self.open = !self.entries.is_empty();
  }

  /// Move the highlight forward (wrapping).
  pub fn next(&mut self) {
    if self.entries.is_empty() {
      return;
    }
    self.index = (self.index + 1) % self.entries.len();
  }

  /// Move the highlight backward (wrapping).
  pub fn prev(&mut self) {
    if self.entries.is_empty() {
      return;
    }
    self.index = (self.index + self.entries.len() - 1) % self.entries.len();
  }

  /// Close the switcher, returning the highlighted window to focus.
  pub fn confirm(&mut self) -> Option<WindowId> {
    if !self.open {
      return None;
    }
    let chosen = self.entries.get(self.index).map(|e| e.window);
    self.cancel();
    chosen
  }

  /// Close the switcher without focusing anything.
  pub fn cancel(&mut self) {
    self.open = false;
    self.entries.clear();
    self.index = 0;
  }

  /// The currently highlighted entry.
  pub fn selected(&self) -> Option<&SwitcherEntry> {
    self.open.then(|| self.entries.get(self.index)).flatten()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn entries() -> Vec<SwitcherEntry> {
    vec![
      SwitcherEntry {
        window: 10,
        app: "a".into(),
        title: "A".into(),
      },
      SwitcherEntry {
        window: 11,
        app: "b".into(),
        title: "B".into(),
      },
      SwitcherEntry {
        window: 12,
        app: "c".into(),
        title: "C".into(),
      },
    ]
  }

  #[test]
  fn open_highlights_previous_window() {
    let mut s = Switcher::new();
    s.open(entries());
    assert!(s.open);
    // Starts on index 1 (the previous window).
    assert_eq!(s.selected().map(|e| e.window), Some(11));
  }

  #[test]
  fn cycle_next_and_prev_wrap() {
    let mut s = Switcher::new();
    s.open(entries());
    s.next();
    assert_eq!(s.index, 2);
    s.next();
    assert_eq!(s.index, 0);
    s.prev();
    assert_eq!(s.index, 2);
  }

  #[test]
  fn confirm_returns_highlighted_and_closes() {
    let mut s = Switcher::new();
    s.open(entries());
    s.next(); // index 2
    assert_eq!(s.confirm(), Some(12));
    assert!(!s.open);
    assert!(s.entries.is_empty());
    assert_eq!(s.confirm(), None);
  }

  #[test]
  fn cancel_closes_without_focusing() {
    let mut s = Switcher::new();
    s.open(entries());
    s.cancel();
    assert!(!s.open);
    assert!(s.selected().is_none());
  }

  #[test]
  fn opening_with_no_windows_does_not_open() {
    let mut s = Switcher::new();
    s.open(vec![]);
    assert!(!s.open);
    assert_eq!(s.confirm(), None);
  }

  #[test]
  fn single_window_highlights_that_window() {
    let mut s = Switcher::new();
    s.open(vec![SwitcherEntry {
      window: 7,
      app: "x".into(),
      title: "X".into(),
    }]);
    assert_eq!(s.index, 0);
    assert_eq!(s.confirm(), Some(7));
  }
}
