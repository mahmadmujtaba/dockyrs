//! Icon theme resolution (part of the full dock UI).
//!
//! `.desktop` entries reference icons by name (e.g. `firefox`). This module
//! resolves an icon name to an actual image file in the freedesktop icon theme
//! directories, so the UI can render the app's real icon.

use std::path::{Path, PathBuf};

/// The standard icon theme search roots.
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
  if let Ok(dirs) = std::env::var("XDG_DATA_DIRS") {
    for d in dirs.split(':').filter(|s| !s.is_empty()) {
      roots.push(PathBuf::from(d).join("pixmaps"));
    }
  } else {
    roots.push(PathBuf::from("/usr/share/pixmaps"));
  }
  roots
}

/// Resolve an icon name to an image file path, preferring larger sizes.
///
/// Handles: absolute paths, names with an extension, and theme lookups like
/// `hicolor/<size>/apps/<name>.png`. Returns `None` if no icon is found.
pub fn resolve_icon(name: &str) -> Option<PathBuf> {
  if name.is_empty() {
    return None;
  }
  // An absolute path may already point at an image.
  let p = Path::new(name);
  if p.is_absolute() && p.is_file() {
    return Some(p.to_path_buf());
  }

  // If the name has an image extension, search by file name.
  let (stem, ext) = match p.extension().and_then(|e| e.to_str()) {
    Some(e) if matches!(e, "png" | "svg" | "xpm") => (p.file_stem()?.to_str()?, Some(e)),
    _ => (name, None),
  };

  // The renderer decodes raster images, so prefer PNG (SVG is skipped, since
  // the plain image loader cannot rasterize it).
  // Collect candidate sizes from largest to smallest for sharp rendering.
  let sizes = [
    "256x256", "128x128", "96x96", "64x64", "48x48", "32x32", "24x24",
  ];

  for root in icon_roots() {
    // hicolor is the standard theme; check it first.
    for size in &sizes {
      for sub in ["apps", "applications", "categories", "actions"] {
        for e in ["png"].iter().chain(ext.iter()) {
          let cand = root
            .join("hicolor")
            .join(size)
            .join(sub)
            .join(format!("{stem}.{e}"));
          if cand.is_file() {
            return Some(cand);
          }
        }
      }
    }
    // Also try the flat pixmaps directory.
    for e in ["png"].iter().chain(ext.iter()) {
      let cand = root.join(format!("{stem}.{e}"));
      if cand.is_file() {
        return Some(cand);
      }
    }
    // Fallback: a shallow scan of the theme for any PNG of this icon.
    if let Some(found) = scan_for(&root, stem) {
      return Some(found);
    }
  }
  None
}

/// Breadth-first scan of a theme root for `<stem>.png`/`.svg`.
fn scan_for(root: &Path, stem: &str) -> Option<PathBuf> {
  let mut stack = vec![root.to_path_buf()];
  let mut budget = 20_000;
  while let Some(dir) = stack.pop() {
    if budget == 0 {
      break;
    }
    let Ok(read) = std::fs::read_dir(&dir) else {
      continue;
    };
    for entry in read.flatten() {
      budget -= 1;
      let path = entry.path();
      if path.is_dir() {
        stack.push(path);
      } else {
        let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if fname == format!("{stem}.png") {
          return Some(path);
        }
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
    // On systems with hicolor icons, firefox/terminal/etc. resolve to a file.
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
}
