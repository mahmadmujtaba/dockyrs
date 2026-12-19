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

/// Resolve the configured edge, falling back to bottom for unknown values.
pub fn edge_from_config(config: &Config) -> Edge {
  Edge::parse(&config.dock.position).unwrap_or(Edge::Bottom)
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
}
