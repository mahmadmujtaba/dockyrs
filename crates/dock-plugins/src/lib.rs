//! Plugin host (feature E-1) and built-in widgets (S-4).
//!
//! The runtime uses `wasmtime` with a capability-gated host API. This crate
//! starts with the capability model and built-in widget definitions; the
//! wasmtime host is layered on top.

use std::collections::HashSet;

/// A capability a plugin may be granted. Plugins get only what they declare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
  ReadClock,
  ReadBattery,
  ReadBadges,
  WriteBadges,
}

impl Capability {
  pub fn as_str(&self) -> &'static str {
    match self {
      Capability::ReadClock => "clock.read",
      Capability::ReadBattery => "battery.read",
      Capability::ReadBadges => "badge.read",
      Capability::WriteBadges => "badge.write",
    }
  }
}

/// A plugin's declared permissions.
#[derive(Debug, Clone, Default)]
pub struct Capabilities(HashSet<Capability>);

impl Capabilities {
  pub fn new(caps: impl IntoIterator<Item = Capability>) -> Self {
    Self(caps.into_iter().collect())
  }

  pub fn allows(&self, cap: Capability) -> bool {
    self.0.contains(&cap)
  }
}

/// Host-side plugin registry: tracks which plugins are enabled.
pub struct PluginRegistry {
  enabled: Vec<String>,
}

impl PluginRegistry {
  pub fn new() -> Self {
    Self {
      enabled: Vec::new(),
    }
  }

  pub fn enable(&mut self, id: impl Into<String>) {
    let id = id.into();
    if !self.enabled.contains(&id) {
      self.enabled.push(id);
    }
  }

  pub fn disable(&mut self, id: &str) {
    self.enabled.retain(|p| p != id);
  }

  pub fn enabled_ids(&self) -> &[String] {
    &self.enabled
  }
}

impl Default for PluginRegistry {
  fn default() -> Self {
    Self::new()
  }
}

/// Built-in widget identifiers (feature S-4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinWidget {
  Battery,
  Clock,
  QuickToggles,
}

impl BuiltinWidget {
  pub fn id(&self) -> &'static str {
    match self {
      BuiltinWidget::Battery => "battery",
      BuiltinWidget::Clock => "clock",
      BuiltinWidget::QuickToggles => "quick-toggles",
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn capability_check() {
    let caps = Capabilities::new([Capability::ReadClock]);
    assert!(caps.allows(Capability::ReadClock));
    assert!(!caps.allows(Capability::ReadBattery));
  }

  #[test]
  fn registry_enable_disable() {
    let mut reg = PluginRegistry::new();
    reg.enable("clock");
    reg.enable("clock");
    assert_eq!(reg.enabled_ids(), &["clock"]);
    reg.disable("clock");
    assert!(reg.enabled_ids().is_empty());
  }
}
