//! Config/state storage on disk (C-2 persistence, E-2, R-6).
//!
//! Resolves the per-OS config directory via the `directories` crate:
//! - Linux: `$XDG_CONFIG_HOME/dockyrs` (or `~/.config/dockyrs`)
//! - macOS: `~/Library/Application Support/dockyrs`
//! - Windows: `%APPDATA%\dockyrs`
//!
//! Writes are atomic (write temp, rename) so a crash never corrupts the file.

use crate::config::{Config, ConfigError};
use std::path::{Path, PathBuf};

/// Directory holding dockyrs config files.
pub fn config_dir() -> PathBuf {
  directories::ProjectDirs::from("", "", "dockyrs")
    .map(|d| d.config_dir().to_path_buf())
    .unwrap_or_else(|| PathBuf::from(".dockyrs"))
}

/// Path to the main config file (`config.toml`).
pub fn config_path() -> PathBuf {
  config_dir().join("config.toml")
}

/// Load the config from `path`, falling back to defaults when the file does
/// not exist or is invalid (E-2: invalid config → clear error, safe defaults).
pub fn load_config(path: &Path) -> Config {
  match Config::load(path) {
    Ok(config) => config,
    Err(ConfigError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => Config::default(),
    Err(e) => {
      tracing::warn!(path = %path.display(), error = %e, "config invalid; using defaults");
      Config::default()
    }
  }
}

/// Save the config atomically, creating the config directory if needed.
pub fn save_config(path: &Path, config: &Config) -> Result<(), ConfigError> {
  if let Some(parent) = path.parent() {
    std::fs::create_dir_all(parent).map_err(ConfigError::Io)?;
  }
  config.save(path)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn config_dir_is_absolute_or_relative() {
    let dir = config_dir();
    assert!(!dir.as_os_str().is_empty());
    assert!(dir.ends_with("dockyrs"));
  }

  #[test]
  fn missing_config_yields_defaults() {
    let path = std::env::temp_dir().join("dockyrs-missing-config.toml");
    let _ = std::fs::remove_file(&path);
    let cfg = load_config(&path);
    assert_eq!(cfg.dock.position, "bottom");
  }

  #[test]
  fn roundtrips_config_to_disk() {
    let dir = std::env::temp_dir().join(format!("dockyrs-cfg-{}", std::process::id()));
    let path = dir.join("config.toml");
    let mut cfg = Config::default();
    cfg.dock.pinned_apps = vec!["a".into(), "b".into()];
    save_config(&path, &cfg).unwrap();

    let loaded = load_config(&path);
    assert_eq!(
      loaded.dock.pinned_apps,
      vec!["a".to_string(), "b".to_string()]
    );
    std::fs::remove_dir_all(&dir).ok();
  }
}
