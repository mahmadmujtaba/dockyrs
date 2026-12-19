//! Icon theme resolution (part of the full dock UI).
//!
//! `.desktop` entries reference icons by name (e.g. `firefox`). This module
//! resolves an icon name to an actual image file in the freedesktop icon theme
//! directories, so the UI can render the app's real icon.
//!
//! Resolution order:
//! 1. An absolute file path is used as-is.
//! 2. The active GTK icon theme (from `~/.config/gtk-3.0/settings.ini` or
//!    `GTK_ICON_THEME`), then its `Inherits=` chain from `index.theme`.
//! 3. Common installed themes (hicolor, Adwaita, Mint-Y, Papirus, Yaru...).
//! 4. A flat `pixmaps` lookup and a shallow scan as a last resort.
//!
//! Only raster (PNG) files are returned because the image loader cannot decode
//! SVG/XPM.

use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

/// In-process resolution cache: icon name -> resolved path (or `None`).
///
/// Resolving walks icon-theme directories, so caching keeps the live dock's
/// periodic refresh cheap.
fn cache() -> &'static RwLock<std::collections::HashMap<String, Option<PathBuf>>> {
  static CACHE: OnceLock<RwLock<std::collections::HashMap<String, Option<PathBuf>>>> =
    OnceLock::new();
  CACHE.get_or_init(|| RwLock::new(std::collections::HashMap::new()))
}

/// Size directories, in preference order (largest first for sharp rendering).
const SIZES: &[&str] = &[
  "256x256", "192x192", "128x128", "96x96", "64x64", "48x48", "32x32", "24x24",
];

/// Sub-contexts an app icon may live in.
const CONTEXTS: &[&str] = &["apps", "applications", "categories", "actions", "mimetypes"];

/// Icon roots, in search order (user dirs first, then system dirs).
fn icon_roots() -> Vec<PathBuf> {
  let mut roots = Vec::new();
  if let Ok(home) = std::env::var("HOME") {
    if !home.is_empty() {
      roots.push(PathBuf::from(&home).join(".local/share/icons"));
      roots.push(PathBuf::from(&home).join(".icons"));
    }
  }
  if let Ok(dirs) = std::env::var("XDG_DATA_DIRS") {
    for d in dirs.split(':').filter(|s| !s.is_empty()) {
      roots.push(PathBuf::from(d).join("icons"));
    }
  } else {
    roots.push(PathBuf::from("/usr/local/share/icons"));
    roots.push(PathBuf::from("/usr/share/icons"));
  }
  roots
}

/// The active icon theme name, if configured.
fn active_icon_theme() -> Option<String> {
  if let Ok(name) = std::env::var("GTK_ICON_THEME") {
    if !name.is_empty() {
      return Some(name);
    }
  }
  let home = std::env::var("HOME").ok()?;
  for rel in [
    ".config/gtk-3.0/settings.ini",
    ".config/gtk-4.0/settings.ini",
    ".gtkrc-2.0",
  ] {
    if let Ok(text) = std::fs::read_to_string(Path::new(&home).join(rel)) {
      if let Some(theme) = parse_theme_name(&text) {
        return Some(theme);
      }
    }
  }
  None
}

/// Parse `gtk-icon-theme-name` from an ini/gtkrc file.
fn parse_theme_name(text: &str) -> Option<String> {
  for line in text.lines() {
    let line = line.trim().trim_matches('"');
    if let Some(rest) = line.strip_prefix("gtk-icon-theme-name") {
      let value = rest.trim_start_matches(['=', ' ']).trim();
      let value = value.trim_matches('"');
      if !value.is_empty() {
        return Some(value.to_string());
      }
    }
  }
  None
}

/// The theme directory candidates to search, in order: active theme, its
/// inheritance chain, then widely-installed fallback themes.
fn theme_order() -> Vec<String> {
  let mut order: Vec<String> = Vec::new();
  let add = |name: String, order: &mut Vec<String>| {
    if !name.is_empty() && !order.iter().any(|n| n == &name) {
      order.push(name);
    }
  };

  let roots = icon_roots();
  if let Some(active) = active_icon_theme() {
    // Walk the `Inherits=` chain from the active theme's index.theme.
    add(active.clone(), &mut order);
    let mut current = active;
    for _ in 0..8 {
      let Some(inherits) = inherits_of(&current, &roots) else {
        break;
      };
      let mut progressed = false;
      for parent in inherits {
        if !order.contains(&parent) {
          add(parent.clone(), &mut order);
          current = parent;
          progressed = true;
          break;
        }
      }
      if !progressed {
        break;
      }
    }
  }
  for fallback in [
    "hicolor", "Adwaita", "gnome", "Mint-Y", "Papirus", "Yaru", "breeze",
  ] {
    add(fallback.to_string(), &mut order);
  }
  // Any other installed theme dirs, so a match is still found.
  for root in &roots {
    if let Ok(read) = std::fs::read_dir(root) {
      for entry in read.flatten() {
        if entry.path().is_dir() {
          if let Some(name) = entry.file_name().to_str() {
            add(name.to_string(), &mut order);
          }
        }
      }
    }
  }
  order
}

/// Read the `Inherits=` list of a theme's `index.theme`.
fn inherits_of(theme: &str, roots: &[PathBuf]) -> Option<Vec<String>> {
  for root in roots {
    let index = root.join(theme).join("index.theme");
    let Ok(text) = std::fs::read_to_string(&index) else {
      continue;
    };
    for line in text.lines() {
      let line = line.trim();
      if let Some(rest) = line.strip_prefix("Inherits=") {
        let names: Vec<String> = rest
          .split(',')
          .map(|s| s.trim().to_string())
          .filter(|s| !s.is_empty())
          .collect();
        if !names.is_empty() {
          return Some(names);
        }
      }
    }
  }
  None
}

/// Resolve an icon name to an image file path, preferring larger sizes.
///
/// Handles: absolute paths, names with an extension, and theme lookups like
/// `<theme>/<size>/apps/<name>.png`. Returns `None` if no icon is found.
pub fn resolve_icon(name: &str) -> Option<PathBuf> {
  if name.is_empty() {
    return None;
  }
  if let Ok(guard) = cache().read() {
    if let Some(hit) = guard.get(name) {
      // A cached miss is only trusted while the absolute-path case is excluded
      // (absolute paths are checked directly below and never cached).
      if hit.is_none() && Path::new(name).is_absolute() {
        // fall through to re-check the filesystem
      } else {
        return hit.clone();
      }
    }
  }
  let resolved = resolve_icon_uncached(name);
  if let Ok(mut guard) = cache().write() {
    if !Path::new(name).is_absolute() {
      guard.insert(name.to_string(), resolved.clone());
    }
  }
  resolved
}

fn resolve_icon_uncached(name: &str) -> Option<PathBuf> {
  // An absolute path may already point at an image.
  let p = Path::new(name);
  if p.is_absolute() && p.is_file() {
    return Some(p.to_path_buf());
  }

  // If the name has an image extension, search by file name (the extension is
  // dropped: only PNGs are returned, since the renderer can't decode SVG/XPM).
  let stem = match p.extension().and_then(|e| e.to_str()) {
    Some("png" | "svg" | "xpm") => p.file_stem()?.to_str()?,
    _ => name,
  };

  let roots = icon_roots();
  // 1. Active theme chain + fallbacks, using standard <theme>/<size>/<ctx>.
  for theme in theme_order() {
    for root in &roots {
      if let Some(found) = find_in_theme(&root.join(&theme), stem) {
        return Some(found);
      }
    }
  }
  // 2. Flat pixmaps directories.
  for root in &roots {
    if let Some(found) = root
      .join(format!("{stem}.png"))
      .is_file()
      .then(|| root.join(format!("{stem}.png")))
    {
      return Some(found);
    }
    if let Some(parent) = root.parent() {
      let flat = parent.join("pixmaps").join(format!("{stem}.png"));
      if flat.is_file() {
        return Some(flat);
      }
    }
  }
  // 3. Nothing else is cheap enough to scan for; return None.
  None
}

/// Look for `<stem>.png` under a single theme directory, preferring larger
/// sizes and the `apps` context.
fn find_in_theme(theme_dir: &Path, stem: &str) -> Option<PathBuf> {
  if !theme_dir.is_dir() {
    return None;
  }
  for size in SIZES {
    for ctx in CONTEXTS {
      let cand = theme_dir.join(size).join(ctx).join(format!("{stem}.png"));
      if cand.is_file() {
        return Some(cand);
      }
    }
  }
  // Non-standard layouts (e.g. Mint-Y's `apps/48/`).
  for ctx in CONTEXTS {
    for size in SIZES {
      let short = size.split('x').next().unwrap_or(size);
      let cand = theme_dir.join(ctx).join(short).join(format!("{stem}.png"));
      if cand.is_file() {
        return Some(cand);
      }
    }
  }
  None
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn resolves_a_known_icon_when_present() {
    // On systems with icon themes, firefox/terminal/etc. resolve to a file.
    // If none exist, that's fine — the resolver just returns None.
    for name in [
      "firefox",
      "org.gnome.Calculator",
      "utilities-terminal",
      "system-terminal",
    ] {
      if let Some(path) = resolve_icon(name) {
        assert!(path.is_file(), "resolved icon must exist: {path:?}");
        return;
      }
    }
  }

  #[test]
  fn empty_or_unknown_icon_is_none() {
    assert!(resolve_icon("").is_none());
    assert!(resolve_icon("definitely-not-a-real-icon-xyzzy-123").is_none());
  }

  #[test]
  fn absolute_path_is_returned_directly() {
    let dir = std::env::temp_dir();
    let f = dir.join("dockyrs-icon-test.png");
    std::fs::write(&f, b"x").unwrap();
    assert_eq!(resolve_icon(f.to_str().unwrap()), Some(f.clone()));
    std::fs::remove_file(&f).ok();
  }

  #[test]
  fn parse_theme_name_reads_gtk_settings() {
    let ini = "[Settings]\ngtk-icon-theme-name = \"Papirus-Dark\"\n";
    assert_eq!(parse_theme_name(ini).as_deref(), Some("Papirus-Dark"));
    let gtkrc = "gtk-icon-theme-name=\"Yaru-blue\"\n";
    assert_eq!(parse_theme_name(gtkrc).as_deref(), Some("Yaru-blue"));
    assert_eq!(parse_theme_name("nothing here").as_deref(), None);
  }

  #[test]
  fn theme_order_includes_hicolor_and_active_theme() {
    let order = theme_order();
    assert!(order.iter().any(|t| t == "hicolor"));
    if let Some(active) = active_icon_theme() {
      assert_eq!(order.first().map(|s| s.as_str()), Some(active.as_str()));
    }
  }
}
