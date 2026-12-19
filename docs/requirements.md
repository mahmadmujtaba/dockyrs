# dockyrs — Requirements

> `dockyrs` is a cross-platform dock application for Linux, macOS, and Windows.

All listed features are in scope — there is no MVP split. Cross-platform support is a primary, non-negotiable requirement.

## 1. Target Platforms

- **Linux** — X11 and Wayland
- **macOS**
- **Windows**

## 2. Core

- App launcher with icons, pinned apps, and running apps
- Auto-hide and always-visible modes; configurable dock position (edges/corners)
- Window previews on hover; click to focus or minimize
- Smart grouping for apps with multiple windows
- Dock magnification and smooth animations
- Drag-and-drop reorder and pinning

## 3. Navigation

- Workspaces / virtual desktops switcher
- Per-app window list with quick focus
- Alt-Tab integration
- Minimize-to-dock and unminimize animations

## 4. Customization

- Themes, icon packs, blur/transparency, icon size, and spacing
- Multi-monitor support with per-display configuration
- DPI-aware scaling

## 5. System Integration

- Right-click app menus (quit, pin, new window)
- Taskbar integration and system tray/status area
- Notification badge counts
- Optional widgets: battery, clock, quick toggles

## 6. Performance & Reliability

- Low CPU and memory usage
- Smooth 60fps animations
- Native behavior on all three platforms
- Error recovery, single-instance behavior, persistent configuration

## 7. Extensibility

- Plugins / docklets
- Human-editable config file
- CLI and scripting API

## 8. Polish & Accessibility

- Keyboard navigation
- Accessibility support (screen readers)
- Onboarding and sensible defaults
