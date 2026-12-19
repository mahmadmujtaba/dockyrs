//! User-editable TOML configuration (feature E-2).

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Top-level dock configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct Config {
  pub dock: DockConfig,
  pub appearance: AppearanceConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DockConfig {
  /// `true` = auto-hide, `false` = always visible (C-4).
  pub auto_hide: bool,
  /// Screen edge: `"bottom" | "top" | "left" | "right"` (C-5).
  pub position: String,
  /// Pinned application ids, in display order (C-2).
  pub pinned_apps: Vec<String>,
}

impl Default for DockConfig {
  fn default() -> Self {
    Self {
      auto_hide: false,
      position: "bottom".to_string(),
      pinned_apps: Vec::new(),
    }
  }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
  pub theme: String,
  pub icon_size: u32,
  pub spacing: u32,
  pub blur: bool,
  pub transparency: f32,
}

impl Default for AppearanceConfig {
  fn default() -> Self {
    Self {
      theme: "default".to_string(),
      icon_size: 48,
      spacing: 8,
      blur: true,
      transparency: 0.85,
    }
  }
}

impl Config {
  /// Load from a TOML file. Invalid files return an error and the caller
  /// falls back to defaults (E-2).
  pub fn load(path: &Path) -> Result<Self, ConfigError> {
    let text = std::fs::read_to_string(path).map_err(ConfigError::Io)?;
    let config: Config = toml::from_str(&text).map_err(ConfigError::Parse)?;
    Ok(config)
  }

  /// Serialize to TOML and write atomically.
  pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
    let text = toml::to_string_pretty(self).map_err(ConfigError::Serialize)?;
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text).map_err(ConfigError::Io)?;
    std::fs::rename(&tmp, path).map_err(ConfigError::Io)?;
    Ok(())
  }
}

#[derive(Debug)]
pub enum ConfigError {
  Io(std::io::Error),
  Parse(toml::de::Error),
  Serialize(toml::ser::Error),
}

impl std::fmt::Display for ConfigError {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      ConfigError::Io(e) => write!(f, "config io error: {e}"),
      ConfigError::Parse(e) => write!(f, "config parse error: {e}"),
      ConfigError::Serialize(e) => write!(f, "config serialize error: {e}"),
    }
  }
}

impl std::error::Error for ConfigError {}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn default_config_roundtrips_toml() {
    let cfg = Config::default();
    let text = toml::to_string_pretty(&cfg).unwrap();
    let parsed: Config = toml::from_str(&text).unwrap();
    assert_eq!(parsed.dock.position, cfg.dock.position);
    assert_eq!(parsed.appearance.icon_size, cfg.appearance.icon_size);
  }

  #[test]
  fn partial_config_uses_defaults() {
    let parsed: Config = toml::from_str("[dock]\nauto_hide = true\n").unwrap();
    assert!(parsed.dock.auto_hide);
    assert_eq!(parsed.dock.position, "bottom");
  }
}
