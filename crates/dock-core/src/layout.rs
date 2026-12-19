//! Dock layout helpers: positioning along an edge (feature C-5).

use crate::config::Config;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
  Bottom,
  Top,
  Left,
  Right,
}

impl Edge {
  pub fn parse(s: &str) -> Option<Self> {
    match s {
      "bottom" => Some(Edge::Bottom),
      "top" => Some(Edge::Top),
      "left" => Some(Edge::Left),
      "right" => Some(Edge::Right),
      _ => None,
    }
  }

  pub fn as_str(&self) -> &'static str {
    match self {
      Edge::Bottom => "bottom",
      Edge::Top => "top",
      Edge::Left => "left",
      Edge::Right => "right",
    }
  }
}

/// The four screen corners a dock can be anchored in (C-5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
  BottomLeft,
  BottomRight,
  TopLeft,
  TopRight,
}

impl Corner {
  pub fn parse(s: &str) -> Option<Self> {
    match s {
      "bottom-left" | "bottom_left" => Some(Corner::BottomLeft),
      "bottom-right" | "bottom_right" => Some(Corner::BottomRight),
      "top-left" | "top_left" => Some(Corner::TopLeft),
      "top-right" | "top_right" => Some(Corner::TopRight),
      _ => None,
    }
  }

  pub fn as_str(&self) -> &'static str {
    match self {
      Corner::BottomLeft => "bottom-left",
      Corner::BottomRight => "bottom-right",
      Corner::TopLeft => "top-left",
      Corner::TopRight => "top-right",
    }
  }
}

/// A dock position: along a full screen edge, or anchored in a corner (C-5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
  Edge(Edge),
  Corner(Corner),
}

impl Position {
  /// Parse a position string, accepting edges (`bottom`), corners
  /// (`bottom-left`), and the `corner:`/`edge:` prefixes.
  pub fn parse(s: &str) -> Option<Self> {
    let s = s.trim();
    if let Some(rest) = s.strip_prefix("corner:") {
      return Corner::parse(rest).map(Position::Corner);
    }
    if let Some(rest) = s.strip_prefix("edge:") {
      return Edge::parse(rest).map(Position::Edge);
    }
    if let Some(edge) = Edge::parse(s) {
      return Some(Position::Edge(edge));
    }
    Corner::parse(s).map(Position::Corner)
  }

  /// The edge this position sits on (corners map to their horizontal or
  /// vertical edge; for pointer-edge purposes a corner reports its nearest
  /// edge via `edge()`).
  pub fn edge(&self) -> Edge {
    match self {
      Position::Edge(e) => *e,
      Position::Corner(Corner::BottomLeft | Corner::BottomRight) => Edge::Bottom,
      Position::Corner(Corner::TopLeft | Corner::TopRight) => Edge::Top,
    }
  }
}

/// Resolve the configured edge, falling back to bottom for unknown values.
pub fn edge_from_config(config: &Config) -> Edge {
  Edge::parse(&config.dock.position).unwrap_or(Edge::Bottom)
}

/// Resolve the configured position (edge or corner), falling back to bottom.
pub fn position_from_config(config: &Config) -> Position {
  Position::parse(&config.dock.position).unwrap_or(Position::Edge(Edge::Bottom))
}

/// The dock's rectangle on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
  pub x: f64,
  pub y: f64,
  pub width: f64,
  pub height: f64,
}

/// Compute the dock's rectangle for a position on a screen with the given
/// dock span (length along the edge) and thickness.
///
/// Returns the rect in screen coordinates (origin top-left).
pub fn dock_rect(position: Position, screen: Screen, dock_span: f64, dock_thickness: f64) -> Rect {
  let (w, h) = (screen.width as f64, screen.height as f64);
  match position {
    Position::Edge(Edge::Bottom) => Rect {
      x: (w - dock_span) / 2.0,
      y: h - dock_thickness,
      width: dock_span,
      height: dock_thickness,
    },
    Position::Edge(Edge::Top) => Rect {
      x: (w - dock_span) / 2.0,
      y: 0.0,
      width: dock_span,
      height: dock_thickness,
    },
    Position::Edge(Edge::Left) => Rect {
      x: 0.0,
      y: (h - dock_span) / 2.0,
      width: dock_thickness,
      height: dock_span,
    },
    Position::Edge(Edge::Right) => Rect {
      x: w - dock_thickness,
      y: (h - dock_span) / 2.0,
      width: dock_thickness,
      height: dock_span,
    },
    Position::Corner(Corner::BottomLeft) => Rect {
      x: 0.0,
      y: h - dock_thickness,
      width: dock_span,
      height: dock_thickness,
    },
    Position::Corner(Corner::BottomRight) => Rect {
      x: w - dock_span,
      y: h - dock_thickness,
      width: dock_span,
      height: dock_thickness,
    },
    Position::Corner(Corner::TopLeft) => Rect {
      x: 0.0,
      y: 0.0,
      width: dock_span,
      height: dock_thickness,
    },
    Position::Corner(Corner::TopRight) => Rect {
      x: w - dock_span,
      y: 0.0,
      width: dock_span,
      height: dock_thickness,
    },
  }
}

/// Screen dimensions in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Screen {
  pub width: u32,
  pub height: u32,
}

/// A pointer position in screen coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pointer {
  pub x: f64,
  pub y: f64,
}

/// Width of the band along the dock's edge that reveals a hidden dock.
pub const TRIGGER_BAND: u32 = 4;

/// Time the pointer must leave the revealed dock before it hides again.
pub const HIDE_DELAY_MS: u64 = 150;

/// Which part of the screen a pointer is over, relative to the dock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerZone {
  /// Within the trigger band at the dock's edge.
  AtEdge,
  /// Over the dock's revealed area (sized by `dock_size`).
  OverDock,
  /// Away from the dock.
  Away,
}

/// Where the pointer is relative to the dock positioned on `edge`.
pub fn pointer_zone(edge: Edge, screen: Screen, dock_size: u32, pointer: Pointer) -> PointerZone {
  let px = pointer.x;
  let py = pointer.y;
  let (w, h) = (screen.width as f64, screen.height as f64);
  let size = dock_size as f64;
  let band = TRIGGER_BAND as f64;

  let (at_edge, over_dock) = match edge {
    Edge::Bottom => (py >= h - band, py >= h - size && py <= h),
    Edge::Top => (py <= band, py <= size && py >= 0.0),
    Edge::Left => (px <= band, px <= size && px >= 0.0),
    Edge::Right => (px >= w - band, px >= w - size && px <= w),
  };

  // The very edge band takes precedence so a pointer at the screen edge is
  // always "at edge" even though it is also within the dock's revealed area.
  if at_edge {
    PointerZone::AtEdge
  } else if over_dock {
    PointerZone::OverDock
  } else {
    PointerZone::Away
  }
}

/// Auto-hide state machine (C-4).
///
/// - When `auto_hide` is off, the dock is always visible.
/// - When on, it is shown when the pointer enters the edge band, and hides
///   once the pointer has left the edge/dock for at least `HIDE_DELAY_MS`.
///   Showing is immediate (well within the 150ms bound); hiding happens as
///   soon as the elapsed time since the pointer left reaches the delay.
#[derive(Debug, Clone)]
pub struct AutoHide {
  enabled: bool,
  visible: bool,
  /// Milliseconds since the pointer left the edge/dock, if away.
  away_for_ms: Option<u64>,
}

impl AutoHide {
  pub fn new(enabled: bool) -> Self {
    Self {
      enabled,
      visible: !enabled,
      away_for_ms: None,
    }
  }

  pub fn is_enabled(&self) -> bool {
    self.enabled
  }

  pub fn is_visible(&self) -> bool {
    self.visible
  }

  pub fn set_enabled(&mut self, enabled: bool) {
    if self.enabled == enabled {
      return;
    }
    self.enabled = enabled;
    self.away_for_ms = None;
    // Enabling auto-hide starts hidden until the pointer reaches the edge;
    // disabling makes it always visible.
    self.visible = !enabled;
  }

  /// Advance the state machine by `delta_ms`, given the pointer's zone.
  /// Returns `true` if visibility changed.
  pub fn advance(&mut self, zone: PointerZone, delta_ms: u64) -> bool {
    if !self.enabled {
      let changed = !self.visible;
      self.visible = true;
      return changed;
    }

    match zone {
      PointerZone::AtEdge | PointerZone::OverDock => {
        self.away_for_ms = None;
        if !self.visible {
          // Show immediately on reaching the edge (within the 150ms bound).
          self.visible = true;
          return true;
        }
        false
      }
      PointerZone::Away => {
        if !self.visible {
          return false;
        }
        let elapsed = self.away_for_ms.unwrap_or(0) + delta_ms;
        if elapsed >= HIDE_DELAY_MS {
          self.visible = false;
          self.away_for_ms = None;
          true
        } else {
          self.away_for_ms = Some(elapsed);
          false
        }
      }
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn unknown_edge_falls_back() {
    let mut cfg = Config::default();
    cfg.dock.position = "diagonal".into();
    assert_eq!(edge_from_config(&cfg), Edge::Bottom);
  }

  #[test]
  fn parses_edges() {
    assert_eq!(Edge::parse("left"), Some(Edge::Left));
    assert_eq!(Edge::parse("nope"), None);
    assert_eq!(Edge::Left.as_str(), "left");
  }

  #[test]
  fn parses_positions_including_corners() {
    assert_eq!(
      Position::parse("bottom"),
      Some(Position::Edge(Edge::Bottom))
    );
    assert_eq!(
      Position::parse("top-right"),
      Some(Position::Corner(Corner::TopRight))
    );
    assert_eq!(
      Position::parse("corner:bottom-left"),
      Some(Position::Corner(Corner::BottomLeft))
    );
    assert_eq!(Position::parse("middle"), None);
  }

  #[test]
  fn dock_rect_places_on_edges_and_corners() {
    let screen = Screen {
      width: 1920,
      height: 1080,
    };
    let span = 400.0;
    let thick = 60.0;

    // Bottom edge: centered horizontally, at the bottom.
    let r = dock_rect(Position::Edge(Edge::Bottom), screen, span, thick);
    assert_eq!(r.x, (1920.0 - 400.0) / 2.0);
    assert_eq!(r.y, 1080.0 - 60.0);
    assert_eq!((r.width, r.height), (400.0, 60.0));

    // Right edge: centered vertically, flush right.
    let r = dock_rect(Position::Edge(Edge::Right), screen, span, thick);
    assert_eq!(r.x, 1920.0 - 60.0);
    assert_eq!(r.y, (1080.0 - 400.0) / 2.0);

    // Top-right corner.
    let r = dock_rect(Position::Corner(Corner::TopRight), screen, span, thick);
    assert_eq!(r.x, 1920.0 - 400.0);
    assert_eq!(r.y, 0.0);

    // Bottom-left corner.
    let r = dock_rect(Position::Corner(Corner::BottomLeft), screen, span, thick);
    assert_eq!(r.x, 0.0);
    assert_eq!(r.y, 1080.0 - 60.0);
  }

  #[test]
  fn pointer_zone_detects_edge_and_dock() {
    let screen = Screen {
      width: 1920,
      height: 1080,
    };
    // Bottom dock, 60px thick.
    assert_eq!(
      pointer_zone(
        Edge::Bottom,
        screen,
        60,
        Pointer {
          x: 500.0,
          y: 1079.0
        }
      ),
      PointerZone::AtEdge
    );
    assert_eq!(
      pointer_zone(
        Edge::Bottom,
        screen,
        60,
        Pointer {
          x: 500.0,
          y: 1050.0
        }
      ),
      PointerZone::OverDock
    );
    assert_eq!(
      pointer_zone(Edge::Bottom, screen, 60, Pointer { x: 500.0, y: 300.0 }),
      PointerZone::Away
    );
  }

  #[test]
  fn auto_hide_disabled_is_always_visible() {
    let mut ah = AutoHide::new(false);
    assert!(ah.is_visible());
    assert!(!ah.advance(PointerZone::Away, 1000));
    assert!(ah.is_visible());
  }

  #[test]
  fn auto_hide_shows_immediately_and_hides_after_150ms() {
    let mut ah = AutoHide::new(true);
    assert!(!ah.is_visible()); // hidden initially

    // Pointer reaches edge -> shows immediately (within 150ms).
    assert!(ah.advance(PointerZone::AtEdge, 16));
    assert!(ah.is_visible());

    // Pointer leaves but only 100ms elapsed -> still visible.
    assert!(!ah.advance(PointerZone::Away, 100));
    assert!(ah.is_visible());

    // Another 60ms away crosses the 150ms threshold -> hides.
    assert!(ah.advance(PointerZone::Away, 60));
    assert!(!ah.is_visible());

    // Over the dock keeps it visible; leaving again hides after the delay.
    ah.advance(PointerZone::OverDock, 16);
    assert!(ah.is_visible());
    assert!(!ah.advance(PointerZone::Away, 149));
    assert!(ah.advance(PointerZone::Away, 1));
  }

  #[test]
  fn auto_hide_reentering_edge_resets_away_timer() {
    let mut ah = AutoHide::new(true);
    ah.advance(PointerZone::AtEdge, 16);
    assert!(!ah.advance(PointerZone::Away, 100)); // away 100ms, still visible
    assert!(!ah.advance(PointerZone::AtEdge, 16)); // back at edge
    assert!(!ah.advance(PointerZone::Away, 100)); // timer reset: 100ms
    assert!(ah.is_visible());
    assert!(ah.advance(PointerZone::Away, 50)); // 150ms total -> hides
    assert!(!ah.is_visible());
  }
}
