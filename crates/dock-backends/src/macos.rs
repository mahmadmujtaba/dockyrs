//! macOS app discovery and launch (C-1).
//!
//! Discovers `.app` bundles from the standard application directories and
//! launches them via `open`. Other `Platform` capabilities are not implemented
//! yet (P-3), so they report `Unsupported`.

use dock_platform::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Application directories searched for `.app` bundles.
fn app_dirs() -> Vec<PathBuf> {
  let mut dirs = Vec::new();
  if let Ok(home) = std::env::var("HOME") {
    if !home.is_empty() {
      dirs.push(PathBuf::from(home).join("Applications"));
    }
  }
  dirs.push(PathBuf::from("/Applications"));
  dirs.push(PathBuf::from("/System/Applications"));
  dirs.push(PathBuf::from("/System/Library/CoreServices"));
  dirs
}

/// Parse a `.app` bundle's `Info.plist` (XML) into an `AppInfo`.
pub fn app_from_bundle(bundle: &Path) -> Option<AppInfo> {
  let plist = std::fs::read_to_string(bundle.join("Contents/Info.plist")).ok();
  let name = plist
    .as_deref()
    .and_then(|text| plist_string(text, "CFBundleDisplayName"))
    .or_else(|| {
      plist
        .as_deref()
        .and_then(|text| plist_string(text, "CFBundleName"))
    })
    .or_else(|| {
      bundle
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.to_string())
    })?;
  Some(AppInfo {
    id: name.clone(),
    name,
    icon: None,
  })
}

/// Extract a string value for `key` from an XML plist.
///
/// Looks for `<key>key</key>` followed by `<string>value</string>`.
fn plist_string(xml: &str, key: &str) -> Option<String> {
  let key_tag = format!("<key>{key}</key>");
  let pos = xml.find(&key_tag)?;
  let rest = &xml[pos + key_tag.len()..];
  let start = rest.find("<string>")? + "<string>".len();
  let end = rest[start..].find("</string>")? + start;
  let value = rest[start..end].trim();
  (!value.is_empty()).then(|| value.to_string())
}

/// macOS platform backend (C-1 discovery/launch; rest returns `Unsupported`).
pub struct MacosBackend {
  index: HashMap<String, PathBuf>,
}

impl MacosBackend {
  pub fn new() -> PlatformResult<Self> {
    let mut index = HashMap::new();
    for dir in app_dirs() {
      if let Ok(read) = std::fs::read_dir(&dir) {
        for entry in read.flatten() {
          let path = entry.path();
          if path.extension().and_then(|e| e.to_str()) == Some("app") {
            if let Some(app) = app_from_bundle(&path) {
              index.entry(app.id).or_insert(path);
            }
          }
        }
      }
    }
    Ok(Self { index })
  }
}

impl Platform for MacosBackend {
  fn list_apps(&self) -> PlatformResult<Vec<AppInfo>> {
    let mut apps: Vec<AppInfo> = self
      .index
      .keys()
      .map(|name| AppInfo {
        id: name.clone(),
        name: name.clone(),
        icon: None,
      })
      .collect();
    apps.sort_by_key(|a| a.name.to_lowercase());
    Ok(apps)
  }

  fn launch(&self, app: &AppId) -> PlatformResult<()> {
    let path = self
      .index
      .get(app)
      .ok_or_else(|| PlatformError::Backend(format!("unknown app: {app}")))?;
    Command::new("open")
      .arg(path)
      .spawn()
      .map(|_| ())
      .map_err(|e| PlatformError::Backend(format!("open: {e}")))
  }

  fn list_windows(&self) -> PlatformResult<Vec<WindowInfo>> {
    Err(PlatformError::Unsupported(
      "window listing is not implemented on macOS yet (P-3)".to_string(),
    ))
  }
  fn workspaces(&self) -> PlatformResult<WorkspaceState> {
    Err(PlatformError::Unsupported(
      "workspaces are not implemented on macOS yet (P-3)".to_string(),
    ))
  }
  fn focus_window(&self, _id: WindowId) -> PlatformResult<()> {
    Err(PlatformError::Unsupported(
      "not implemented on macOS yet (P-3)".to_string(),
    ))
  }
  fn minimize_window(&self, _id: WindowId) -> PlatformResult<()> {
    Err(PlatformError::Unsupported(
      "not implemented on macOS yet (P-3)".to_string(),
    ))
  }
  fn quit_app(&self, _app: &AppId) -> PlatformResult<()> {
    Err(PlatformError::Unsupported(
      "not implemented on macOS yet (P-3)".to_string(),
    ))
  }
  fn tray_items(&self) -> PlatformResult<Vec<TrayItem>> {
    Err(PlatformError::Unsupported(
      "not implemented on macOS yet (P-3)".to_string(),
    ))
  }
  fn register_hotkeys(&self, _keys: &[Hotkey]) -> PlatformResult<()> {
    Err(PlatformError::Unsupported(
      "not implemented on macOS yet (P-3)".to_string(),
    ))
  }

  fn capabilities(&self) -> Vec<Capability> {
    vec![Capability::Events]
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn bundle_dirs_are_nonempty() {
    assert!(!app_dirs().is_empty());
  }

  #[test]
  fn parses_plist_string() {
    let xml = "<key>CFBundleName</key><string>MyApp</string>";
    assert_eq!(plist_string(xml, "CFBundleName").as_deref(), Some("MyApp"));
    assert_eq!(plist_string(xml, "Missing"), None);
  }
}
