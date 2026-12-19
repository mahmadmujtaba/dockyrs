//! Build script: embeds the release version and commit metadata.
//!
//! The single source of truth for the version is the `VERSION` file at the
//! repository root (semantic versioning, `MAJOR.MINOR.PATCH`). It falls back to
//! the crate version (`CARGO_PKG_VERSION`) when the file is absent (e.g. when
//! the crate is built from a packaged source tree).
//!
//! It also records the short git commit SHA and commit date when a `.git`
//! directory is present, so `dockyrs --version` can report exactly which build
//! is running.

use std::path::Path;

fn main() {
  // Re-run when the version file changes.
  println!("cargo:rerun-if-changed=VERSION");
  println!("cargo:rerun-if-changed=../../VERSION");
  println!("cargo:rerun-if-changed=../../.git/HEAD");

  let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
  let version = std::fs::read_to_string(Path::new(&manifest_dir).join("../../VERSION"))
    .ok()
    .map(|s| s.trim().to_string())
    .filter(|s| !s.is_empty())
    .unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into()));

  println!("cargo:rustc-env=DOCKYRS_VERSION={version}");

  // Commit metadata is optional (absent in a source tarball).
  let sha = git_output(&manifest_dir, &["rev-parse", "--short=7", "HEAD"]).unwrap_or_default();
  let date = git_output(&manifest_dir, &["show", "-s", "--format=%cs", "HEAD"]).unwrap_or_default();
  println!("cargo:rustc-env=DOCKYRS_GIT_SHA={sha}");
  println!("cargo:rustc-env=DOCKYRS_GIT_DATE={date}");
  println!(
    "cargo:rustc-env=DOCKYRS_TARGET={}",
    std::env::var("TARGET").unwrap_or_default()
  );
}

/// Run a git command in the workspace root and return its trimmed output.
fn git_output(manifest_dir: &str, args: &[&str]) -> Option<String> {
  let root = Path::new(manifest_dir).join("../..");
  let out = std::process::Command::new("git")
    .args(args)
    .current_dir(root)
    .output()
    .ok()?;
  if !out.status.success() {
    return None;
  }
  let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
  if text.is_empty() {
    None
  } else {
    Some(text)
  }
}
