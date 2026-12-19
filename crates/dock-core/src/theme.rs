//! Themes, icon packs, and appearance resolution (features U-1, U-2, U-4).

use crate::config::{AppearanceConfig, Config};

/// A theme's colors and visual parameters (U-1).
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
  pub id: String,
  pub name: String,
  /// Dock background color as `(r, g, b, a)` in 0..=255.
  pub background: (u8, u8, u8, u8),
  /// Foreground/text color.
  pub foreground: (u8, u8, u8, u8),
  /// Accent color (hover, active indicator).
  pub accent: (u8, u8, u8, u8),
}

impl Theme {
  /// The built-in themes shipped with the dock (U-1 requires at least 2).
  pub fn builtins() -> Vec<Theme> {
    vec![
      Theme {
        id: "default".to_string(),
        name: "Default".to_string(),
        background: (30, 30, 38, 200),
        foreground: (240, 240, 245, 255),
        accent: (90, 160, 250, 255),
      },
      Theme {
        id: "light".to_string(),
        name: "Light".to_string(),
        background: (245, 245, 248, 220),
        foreground: (30, 30, 38, 255),
        accent: (60, 120, 220, 255),
      },
      Theme {
        id: "midnight".to_string(),
        name: "Midnight".to_string(),
        background: (8, 10, 24, 230),
        foreground: (220, 225, 245, 255),
        accent: (150, 130, 255, 255),
      },
    ]
  }

  /// Look up a built-in theme by id, falling back to `default`.
  pub fn resolve(id: &str) -> Theme {
    let builtins = Theme::builtins();
    builtins
      .iter()
      .find(|t| t.id == id)
      .cloned()
      .unwrap_or_else(|| builtins[0].clone())
  }
}

/// A built-in icon pack (U-1). Icon packs select which icon set to use; the
/// actual image resolution is done by the UI/platform layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconPack {
  pub id: String,
  pub name: String,
}

impl IconPack {
  pub fn builtins() -> Vec<IconPack> {
    vec![
      IconPack {
        id: "system".to_string(),
        name: "System".to_string(),
      },
      IconPack {
        id: "monochrome".to_string(),
        name: "Monochrome".to_string(),
      },
    ]
  }

  pub fn resolve(id: &str) -> IconPack {
    let builtins = IconPack::builtins();
    builtins
      .iter()
      .find(|p| p.id == id)
      .cloned()
      .unwrap_or_else(|| builtins[0].clone())
  }
}

/// The effective appearance after resolving theme/pack ids and applying DPI
/// scaling (U-1, U-2, U-4).
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedAppearance {
  pub theme: Theme,
  pub icon_pack: IconPack,
  /// Icon size in physical pixels (scaled by DPI).
  pub icon_size: u32,
  /// Spacing in physical pixels (scaled by DPI).
  pub spacing: u32,
  pub blur: bool,
  pub transparency: f32,
}

/// Scale a logical (CSS) pixel value by a display's DPI scale factor (U-4).
///
/// At 100% → factor 1.0, 150% → 1.5, 200% → 2.0. The result is rounded to the
/// nearest physical pixel.
pub fn scale_for_dpi(logical: u32, scale_factor: f64) -> u32 {
  let scaled = (logical as f64) * scale_factor.max(0.0);
  scaled.round() as u32
}

/// Resolve the appearance for a configuration at a given display scale (U-4).
pub fn resolve_appearance(config: &AppearanceConfig, scale_factor: f64) -> ResolvedAppearance {
  ResolvedAppearance {
    theme: Theme::resolve(&config.theme),
    icon_pack: IconPack::resolve(&config.icon_pack),
    icon_size: scale_for_dpi(config.icon_size, scale_factor),
    spacing: scale_for_dpi(config.spacing, scale_factor),
    blur: config.blur,
    transparency: config.transparency.clamp(0.0, 1.0),
  }
}

/// The effective appearance for a display, honouring per-display overrides
/// (U-3) and that display's DPI scale (U-4).
pub fn appearance_for_display(
  config: &Config,
  display: &str,
  scale_factor: f64,
) -> ResolvedAppearance {
  let mut appearance = config.appearance.clone();
  if let Some(over) = config.displays.get(display) {
    if let Some(theme) = &over.theme {
      appearance.theme = theme.clone();
    }
    if let Some(size) = over.icon_size {
      appearance.icon_size = size;
    }
    if let Some(spacing) = over.spacing {
      appearance.spacing = spacing;
    }
  }
  resolve_appearance(&appearance, scale_factor)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn at_least_two_builtin_themes_and_packs() {
    assert!(Theme::builtins().len() >= 2);
    assert!(IconPack::builtins().len() >= 2);
  }

  #[test]
  fn unknown_theme_falls_back_to_default() {
    let t = Theme::resolve("does-not-exist");
    assert_eq!(t.id, "default");
  }

  #[test]
  fn resolves_theme_and_pack_by_id() {
    let cfg = AppearanceConfig {
      theme: "light".into(),
      icon_pack: "monochrome".into(),
      ..AppearanceConfig::default()
    };
    let r = resolve_appearance(&cfg, 1.0);
    assert_eq!(r.theme.id, "light");
    assert_eq!(r.icon_pack.id, "monochrome");
  }

  #[test]
  fn dpi_scaling_at_100_150_200_percent() {
    assert_eq!(scale_for_dpi(48, 1.0), 48);
    assert_eq!(scale_for_dpi(48, 1.5), 72);
    assert_eq!(scale_for_dpi(48, 2.0), 96);
    // Spacing scales too.
    assert_eq!(scale_for_dpi(8, 1.5), 12);
  }

  #[test]
  fn resolved_appearance_applies_dpi_and_clamps_transparency() {
    let cfg = AppearanceConfig {
      icon_size: 48,
      spacing: 8,
      transparency: 1.7,
      ..AppearanceConfig::default()
    };
    let r = resolve_appearance(&cfg, 2.0);
    assert_eq!(r.icon_size, 96);
    assert_eq!(r.spacing, 16);
    assert_eq!(r.transparency, 1.0);
  }
}
