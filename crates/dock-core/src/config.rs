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
  /// Per-display overrides keyed by monitor name/identifier (C-5).
  pub displays: std::collections::HashMap<String, DisplayConfig>,
  /// Onboarding state (A-3).
  pub onboarding: OnboardingConfig,
}

/// First-run onboarding state (A-3).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OnboardingConfig {
  /// Whether the onboarding flow has been completed or skipped.
  pub completed: bool,
  /// Whether the user explicitly skipped onboarding.
  pub skipped: bool,
}

/// Per-display settings; `None` fields fall back to the global `dock` config.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplayConfig {
  /// Position on this display (edge or corner). Overrides `dock.position`.
  pub position: Option<String>,
  /// Theme id override on this display (U-3).
  pub theme: Option<String>,
  /// Icon size override in logical pixels (U-3).
  pub icon_size: Option<u32>,
  /// Spacing override in logical pixels (U-3).
  pub spacing: Option<u32>,
  /// DPI scale factor for this display, e.g. 1.0, 1.5, 2.0 (U-4).
  pub scale_factor: Option<f64>,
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
  /// Icon pack id (U-1).
  pub icon_pack: String,
  pub icon_size: u32,
  pub spacing: u32,
  pub blur: bool,
  pub transparency: f32,
}

impl Default for AppearanceConfig {
  fn default() -> Self {
    Self {
      theme: "default".to_string(),
      icon_pack: "system".to_string(),
      icon_size: 48,
      spacing: 8,
      blur: true,
      transparency: 0.85,
    }
  }
}

impl Config {
  /// The effective position string for a display: the per-display override if
  /// set, otherwise the global `dock.position` (C-5).
  pub fn position_for_display(&self, display: &str) -> &str {
    self
      .displays
      .get(display)
      .and_then(|d| d.position.as_deref())
      .unwrap_or(&self.dock.position)
  }

  /// Set the position for a specific display, persisting it into the config.
  pub fn set_position_for_display(&mut self, display: &str, position: &str) {
    self
      .displays
      .entry(display.to_string())
      .or_default()
      .position = Some(position.to_string());
  }

  /// Load from a TOML file. Invalid files return an error and the caller
  /// falls back to defaults (E-2).
  pub fn load(path: &Path) -> Result<Self, ConfigError> {
    let text = std::fs::read_to_string(path).map_err(ConfigError::Io)?;
    let config: Config = toml::from_str(&text).map_err(ConfigError::Parse)?;
    Ok(config)
  }

  /// Serialize to TOML and write atomically (write temp, then rename).
  ///
  /// On Windows, renaming over an existing file fails, so the destination is
  /// removed first and the rename is retried.
  pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
    let text = toml::to_string_pretty(self).map_err(ConfigError::Serialize)?;
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text).map_err(ConfigError::Io)?;
    if std::fs::rename(&tmp, path).is_err() {
      // Windows: an existing destination blocks rename; replace it.
      let _ = std::fs::remove_file(path);
      std::fs::rename(&tmp, path).map_err(ConfigError::Io)?;
    }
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
  fn per_display_position_overrides_global() {
    let mut cfg = Config::default();
    assert_eq!(cfg.position_for_display("HDMI-1"), "bottom");

    cfg.set_position_for_display("HDMI-1", "top-right");
    assert_eq!(cfg.position_for_display("HDMI-1"), "top-right");
    // Other displays still use the global default.
    assert_eq!(cfg.position_for_display("DP-1"), "bottom");

    // Round-trips through TOML.
    let text = toml::to_string_pretty(&cfg).unwrap();
    let parsed: Config = toml::from_str(&text).unwrap();
    assert_eq!(parsed.position_for_display("HDMI-1"), "top-right");
  }

  #[test]
  fn partial_config_uses_defaults() {
    let parsed: Config = toml::from_str("[dock]\nauto_hide = true\n").unwrap();
    assert!(parsed.dock.auto_hide);
    assert_eq!(parsed.dock.position, "bottom");
  }
}
