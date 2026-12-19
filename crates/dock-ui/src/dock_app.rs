//! The live dock application window.
//!
//! A borderless, transparent, always-on-top overlay anchored to a screen edge
//! (C-5), rendering real app icons with hover magnification (C-8) and
//! click-to-activate (C-1/C-3/N-2). It is driven by [`dock_core::state::AppState`]
//! so every subsystem (running detection, previews, window lists, workspaces,
//! tray, widgets, drag reorder, context menus, auto-hide) is live, not a
//! static demo.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::dock_view;
use crate::{build_entries, build_widgets, build_workspaces, DockEntryView, WidgetView};
use dock_core::animation::{Animation, MagnifyConfig};
use dock_core::command::Command;
use dock_core::config::Config;
use dock_core::layout::{Corner, Edge, Position};
use dock_core::menu::{self, MenuAction, MenuItem};
use dock_core::message::Message;
use dock_core::state::AppState;
use dock_core::theme::Theme as DockTheme;
use dock_platform::Platform;
use iced::widget::{
  column, container, image, mouse_area, opaque, row, stack, svg, text, tooltip, Space,
};
use iced::{Alignment, Color, Element, Length, Task};

/// How often the dock polls the backend for windows/workspaces/tray (ms).
const REFRESH_MS: u64 = 700;
/// How long the pointer may hover an icon before previews appear (C-6).
const PREVIEW_DELAY_MS: u64 = dock_core::preview::PREVIEW_DELAY_MS;
/// Debounce before clearing the hovered item when the cursor leaves a tile.
const HOVER_CLEAR_DEBOUNCE_MS: u64 = 120;
/// Dock chrome layout constants (logical pixels).
const PILL_RADIUS: f32 = 24.0;
const PILL_PAD_V: f32 = 8.0;
const PILL_PAD_H: f32 = 14.0;
const CHROME_HEIGHT: f32 = 22.0;
const CHROME_GAP: f32 = 6.0;
const TRAY_TILE: f32 = 20.0;
const WINDOW_PAD: f32 = 8.0;

/// A decoded icon, ready to draw without touching the filesystem.
#[derive(Clone)]
enum IconHandle {
  Raster(image::Handle),
  Vector(svg::Handle),
}

impl IconHandle {
  fn load(path: &std::path::Path) -> Option<Self> {
    if !path.is_file() {
      return None;
    }
    let is_svg = path
      .extension()
      .and_then(|e| e.to_str())
      .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    Some(if is_svg {
      Self::Vector(svg::Handle::from_path(path))
    } else {
      Self::Raster(image::Handle::from_path(path))
    })
  }
}

/// Messages handled by the dock window.
#[derive(Debug, Clone)]
pub enum DockAppMessage {
  /// Tick with an elapsed delta in ms (drives animation + timers).
  Tick(u64),
  /// A display frame was presented (vsync-aligned animation driver).
  Frame(Instant),
  /// Periodic backend refresh (windows, workspaces, tray, apps).
  Refresh,
  /// Refresh results came back from the background thread.
  Refreshed(RefreshData),
  /// Hover an item (Some index) or leave (None).
  Hover(Option<usize>),
  /// Primary click on an item -> launch (C-1) or activate (N-2).
  Activate(usize),
  /// Pointer button pressed on an item (C-9 drag start candidate).
  Press(usize),
  /// Pointer button released on an item (C-9: drop or click).
  Release(usize),
  /// Pointer button released anywhere in the dock window (ends a drag, C-9).
  ReleaseAny,
  /// Pointer moved to a position (window-local, logical px) (C-9).
  Move(iced::Point),
  /// Middle click on an item -> open a new window.
  NewWindow(usize),
  /// Right click on an item -> open its context menu (S-1).
  OpenMenu(usize),
  /// Choose a context-menu action (S-1).
  MenuAction { app: String, action: MenuAction },
  /// Click a preview -> focus its window (C-6).
  PreviewFocus(u64),
  /// Click a preview's minimize control (C-6).
  PreviewMinimize(u64),
  /// Click a window in the exposed list -> focus it (C-7).
  WindowActivated(u64),
  /// Minimize a window from the exposed list (C-7).
  WindowMinimized(u64),
  /// Activate a tray item (S-2).
  TrayActivated(String),
  /// Select a workspace in the switcher (N-1).
  WorkspaceSelected(u64),
  /// The cursor entered/left the dock window (auto-hide, C-4).
  PointerOver(bool),
  /// A key was pressed (A-1 keyboard navigation).
  Key(iced::keyboard::Key),
  /// A record of the dock window's id (obtained after boot).
  WindowId(iced::window::Id),
  /// The monitor's logical size (for edge placement).
  MonitorSize(iced::Size),
  /// Re-query the monitor size (after a scale/display change, U-3).
  MonitorRefresh,
  /// A window event (resize/close) from iced.
  WindowResized(iced::Size),
}

/// Data fetched from the backend in the background thread.
#[derive(Debug, Clone)]
pub struct RefreshData {
  pub windows: Vec<dock_platform::WindowInfo>,
  pub workspaces: Option<dock_platform::WorkspaceState>,
  pub tray: Option<Vec<dock_platform::TrayItem>>,
  pub previews: Option<(String, Vec<dock_core::preview::Preview>)>,
  /// Backend window events queued since the last poll.
  pub events: Vec<dock_platform::WindowEvent>,
}

/// The dock window application state.
pub struct DockApp {
  /// The platform-agnostic core state (single source of truth).
  state: AppState,
  /// Render-ready entries derived from `state` (rebuilt on change).
  entries: Vec<DockEntryView>,
  /// Fingerprint of the last built entries, to avoid rebuilding every tick.
  entries_key: u64,
  /// Currently hovered item index.
  hovered: Option<usize>,
  /// Keyboard focus index (A-1).
  focus: Option<usize>,
  /// Magnification config and animation amount (C-8).
  magnify: MagnifyConfig,
  magnify_amount: Animation,
  /// Per-app hover timer so previews appear within the budget (C-6).
  hover_app: Option<String>,
  hover_elapsed: u64,
  /// Preview pipeline: whether previews have been requested for the hovered app.
  previews_requested: bool,
  /// Cached icon path per app id (resolved once).
  icon_cache: HashMap<String, Option<std::path::PathBuf>>,
  /// Decoded icon handles, created once per icon path (not per frame).
  icon_handles: HashMap<std::path::PathBuf, IconHandle>,
  /// Preview thumbnail handles keyed by window; rebuilt only when new
  /// thumbnails arrive so textures are not re-uploaded every frame.
  preview_handles: HashMap<u64, image::Handle>,
  /// Timestamp of the previous presented frame (for real frame deltas).
  last_frame: Option<Instant>,
  /// Open context menu, if any (S-1).
  menu: Option<(String, Vec<MenuItem>)>,
  /// The platform backend (shared so background tasks can query it).
  platform: Arc<dyn Platform>,
  /// Config file path to persist pin/order changes (C-2), if known.
  config_path: Option<std::path::PathBuf>,
  /// Watches the config file for external edits (E-2 hot-reload).
  watcher: Option<dock_core::storage::ConfigWatcher>,
  /// The dock window id (needed to resize/reposition).
  window: Option<iced::window::Id>,
  /// Current window size in logical pixels.
  size: iced::Size,
  /// The monitor's logical size, once known.
  monitor: Option<iced::Size>,
  /// Last time a refresh ran (throttles the refresh loop).
  last_refresh: Instant,
  /// Whether the dock is currently visible (auto-hide, C-4).
  visible: bool,
  /// Timer accumulator for auto-hide hide delay.
  pointer_away_ms: u64,
  /// Debounce timer for clearing the hovered item (ms remaining).
  hover_clear_ms: u64,
  /// Whether the pointer is currently inside the dock window.
  pointer_inside: bool,
  /// Pointer press state for click-vs-drag disambiguation (C-9).
  press: Option<(usize, iced::Point)>,
  /// Last pointer position (window-local logical px).
  last_pos: iced::Point,
  /// Whether a drag is currently in progress (C-9).
  drag_active: bool,
  /// Minute-of-epoch of the last clock widget update.
  last_clock_min: u64,
  /// Last position the window was moved to (to avoid redundant moves).
  placed_at: Option<iced::Point>,
}

impl DockApp {
  pub fn new(
    state: AppState,
    platform: Arc<dyn Platform>,
    config_path: Option<std::path::PathBuf>,
  ) -> Self {
    let entries = build_entries(&state);
    let entries_key = entries_fingerprint(&entries);
    let visible = !state.config.dock.auto_hide;
    let magnify = magnify_config_from(&state.config);
    let watcher = config_path
      .as_deref()
      .map(dock_core::storage::ConfigWatcher::new);
    Self {
      state,
      entries,
      entries_key,
      hovered: None,
      focus: None,
      magnify,
      magnify_amount: Animation::new(0.0, 160.0),
      hover_app: None,
      hover_elapsed: 0,
      previews_requested: false,
      icon_cache: HashMap::new(),
      icon_handles: HashMap::new(),
      preview_handles: HashMap::new(),
      last_frame: None,
      menu: None,
      platform,
      config_path,
      watcher,
      window: None,
      size: iced::Size::new(480.0, 120.0),
      monitor: None,
      last_refresh: Instant::now(),
      visible,
      pointer_away_ms: 0,
      hover_clear_ms: 0,
      pointer_inside: false,
      press: None,
      last_pos: iced::Point::ORIGIN,
      drag_active: false,
      last_clock_min: 0,
      placed_at: None,
    }
  }

  /// Run a core message, execute its commands against the backend, then
  /// rebuild the derived entries.
  fn apply(&mut self, msg: Message) {
    let commands = self.state.update(msg);
    self.run_commands(commands);
    self.rebuild_entries();
  }

  fn run_commands(&mut self, commands: Vec<Command>) {
    for cmd in commands {
      let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match &cmd {
        Command::Launch(id) => self.platform.launch(id).map_err(|e| e.to_string()),
        Command::FocusWindow(id) => self.platform.focus_window(*id).map_err(|e| e.to_string()),
        Command::MinimizeWindow(id) => self
          .platform
          .minimize_window(*id)
          .map_err(|e| e.to_string()),
        Command::QuitApp(id) => self.platform.quit_app(id).map_err(|e| e.to_string()),
        Command::SwitchWorkspace(id) => self
          .platform
          .switch_workspace(*id)
          .map_err(|e| e.to_string()),
        // Config persistence is handled by the host's storage layer (in the
        // binary) — the standalone dock uses `AppState`'s in-memory config, so
        // we write through to the configured path when available.
        Command::SaveConfig(cfg) => {
          if let Some(path) = &self.config_path {
            dock_core::storage::save_config(path, cfg).map_err(|e| format!("save config: {e}"))
          } else {
            Ok(())
          }
        }
      }));
      if let Err(e) = outcome {
        eprintln!("dock command failed (recovered): {e:?}");
      } else if let Ok(Err(e)) = outcome {
        eprintln!("dock command returned error: {e}");
      }
    }
  }

  /// Rebuild the render-ready entries from the core state; caches icon lookups.
  fn rebuild_entries(&mut self) {
    let entries = build_entries_with_cache(&self.state, &mut self.icon_cache);
    let key = entries_fingerprint(&entries);
    if key != self.entries_key || entries.len() != self.entries.len() {
      self.entries_key = key;
      self.entries = entries;
    }
    for path in self.entries.iter().filter_map(|e| e.icon_path.as_ref()) {
      if !self.icon_handles.contains_key(path) {
        if let Some(h) = IconHandle::load(path) {
          self.icon_handles.insert(path.clone(), h);
        }
      }
    }
    // Keep hover/focus in range if the list shrank.
    if self.hovered.is_some_and(|i| i >= self.entries.len()) {
      self.hovered = None;
    }
    if self.focus.is_some_and(|i| i >= self.entries.len()) {
      self.focus = None;
    }
  }

  /// Ask the backend for windows/workspaces/tray and (if hovering) previews.
  fn fetch_refresh(&mut self) -> Task<DockAppMessage> {
    let platform = Arc::clone(&self.platform);
    let hover_app = self.hover_app.clone();
    // Capture thumbnails once per hover (captures are expensive); re-hovering
    // resets the flag.
    let previews_due = self.hover_elapsed >= PREVIEW_DELAY_MS && !self.previews_requested;
    if previews_due {
      self.previews_requested = true;
    }
    // Run the blocking backend queries off the UI thread.
    Task::perform(
      async move {
        let windows = platform.list_windows().unwrap_or_default();
        let workspaces = platform.workspaces().ok();
        let tray = platform.tray_items().ok();
        let events = platform.poll_events();
        let previews = match hover_app {
          Some(app) if previews_due => {
            let wins: Vec<_> = windows.iter().filter(|w| w.app == app).cloned().collect();
            let mut out = Vec::new();
            for w in wins {
              let thumb = platform.thumbnail(w.id, 160, 100).ok().flatten();
              out.push(dock_core::preview::Preview {
                window: w.id,
                title: w.title.clone(),
                thumbnail: thumb,
              });
            }
            Some((app, out))
          }
          _ => None,
        };
        RefreshData {
          windows,
          workspaces,
          tray,
          previews,
          events,
        }
      },
      DockAppMessage::Refreshed,
    )
  }

  /// Whether anything is currently animating and needs the 60fps tick (C-8,
  /// N-4, C-6 hover timer, C-4 auto-hide).
  pub fn is_animating(&self) -> bool {
    self.magnify_amount.is_animating()
      || self.state.minimize_anim.is_animating()
      || (self.hover_app.is_some() && self.hover_elapsed < PREVIEW_DELAY_MS)
      || (self.state.config.dock.auto_hide && self.visible && !self.pointer_inside)
  }

  pub fn update(&mut self, msg: DockAppMessage) -> Task<DockAppMessage> {
    let mut resize_to: Option<iced::Size> = None;
    match msg {
      DockAppMessage::WindowId(id) => {
        self.window = Some(id);
        // Ask the window for its monitor size so edge placement is correct.
        return Task::batch([iced::window::monitor_size(id).map(|s| match s {
          Some(size) => DockAppMessage::MonitorSize(size),
          None => DockAppMessage::Refresh,
        })]);
      }
      DockAppMessage::MonitorSize(size) => {
        self.monitor = Some(size);
        self.placed_at = None;
        resize_to = Some(self.desired_size());
      }
      DockAppMessage::MonitorRefresh => {
        if let Some(id) = self.window {
          return iced::window::monitor_size(id).map(|s| match s {
            Some(size) => DockAppMessage::MonitorSize(size),
            None => DockAppMessage::Refresh,
          });
        }
      }
      DockAppMessage::Frame(now) => {
        // Use the real time between presented frames, clamped so a long stall
        // does not make animations jump.
        let delta = self
          .last_frame
          .map(|prev| now.saturating_duration_since(prev).as_millis() as u64)
          .unwrap_or(16)
          .clamp(1, 50);
        self.last_frame = Some(now);
        return self.update(DockAppMessage::Tick(delta));
      }
      DockAppMessage::Tick(delta) => {
        if !self.is_animating() {
          self.last_frame = None;
        }
        // Keep the clock widget current (updated once per minute).
        let now_secs = std::time::SystemTime::now()
          .duration_since(std::time::UNIX_EPOCH)
          .map(|d| d.as_secs())
          .unwrap_or(0);
        let minute = now_secs / 60;
        if minute != self.last_clock_min {
          self.last_clock_min = minute;
          let text = local_clock_text();
          let mut widgets = self.state.widgets.clone();
          let mut found = false;
          for w in &mut widgets {
            if matches!(w.kind, dock_plugins::BuiltinWidget::Clock) {
              w.data = dock_plugins::WidgetData::Clock(text.clone());
              found = true;
            }
          }
          if found {
            self.state.update(Message::SetWidgets(widgets));
          }
        }
        self.magnify_amount.advance(delta as f64);
        // Advance the minimize/unminimize animation (N-4).
        if self.state.minimize_anim.is_animating() {
          self.state.minimize_anim.advance(delta as f64);
        }
        // Debounced hover clear: only drop the hovered item when the pointer is
        // no longer inside the dock window (moving between tiles or a transient
        // window resize should not clear it).
        if self.hover_clear_ms > 0 {
          self.hover_clear_ms = self.hover_clear_ms.saturating_sub(delta);
          if self.hover_clear_ms == 0 && !self.pointer_inside {
            self.hovered = None;
            self.hover_app = None;
            self.hover_elapsed = 0;
            self.previews_requested = false;
            self.magnify_amount.set_target(0.0);
            self.state.update(Message::HoverApp(None));
          }
        }
        // Advance hover timer (previews appear after the budget).
        if self.hover_app.is_some() {
          self.hover_elapsed = self.hover_elapsed.saturating_add(delta);
        }
        // Auto-hide (C-4): if auto-hide is on and the pointer has left the dock
        // window, hide it once the hide delay has elapsed.
        if self.state.config.dock.auto_hide && self.visible {
          if self.pointer_inside || self.menu.is_some() {
            self.pointer_away_ms = 0;
          } else {
            self.pointer_away_ms = self.pointer_away_ms.saturating_add(delta);
            if self.pointer_away_ms >= dock_core::layout::HIDE_DELAY_MS {
              self.visible = false;
              self.pointer_away_ms = 0;
            }
          }
        }
        // Periodic refresh.
        if self.last_refresh.elapsed() >= Duration::from_millis(REFRESH_MS) {
          self.last_refresh = Instant::now();
          // E-2: pick up external config edits (theme, pinned apps, etc.).
          if let Some(config) = self.watcher.as_mut().and_then(|w| w.poll()) {
            self.state.update(Message::ApplyConfig(config));
            self.magnify = magnify_config_from(&self.state.config);
            // Sync the auto-hide visibility with the new setting.
            self.visible = !self.state.config.dock.auto_hide || self.pointer_inside;
            self.rebuild_entries();
          }
          return self.fetch_refresh();
        }
      }
      DockAppMessage::Refresh => {
        self.last_refresh = Instant::now();
        return self.fetch_refresh();
      }
      DockAppMessage::Refreshed(data) => {
        // Apply any queued backend window events first (focus/minimize sync,
        // workspace changes, N-4).
        for event in data.events {
          self.state.update(Message::WindowEvent(event));
        }
        // Exclude the dock's own window (on X11 the dock window is itself an
        // XWayland client, reported with an empty WM_CLASS as `pid:<ours>`).
        let own_pid = format!("pid:{}", std::process::id());
        let windows: Vec<dock_platform::WindowInfo> = data
          .windows
          .into_iter()
          .filter(|w| w.app != own_pid && w.title != "dockyrs")
          .collect();
        // The window set changed? Update the core state (this also clears stale
        // previews, C-6).
        if self.state.windows != windows {
          self.state.update(Message::SetWindows(windows));
        }
        if let Some(ws) = data.workspaces {
          let current = ws.current;
          self.state.update(Message::SetWorkspaces {
            current,
            all: ws.all,
          });
        }
        if let Some(tray) = data.tray {
          self.state.update(Message::SetTray(tray));
        }
        if let Some((app, previews)) = data.previews {
          if self.hover_app.as_deref() == Some(app.as_str()) {
            for p in &previews {
              if let Some(t) = &p.thumbnail {
                self.preview_handles.insert(
                  p.window,
                  image::Handle::from_rgba(t.width, t.height, t.rgba.clone()),
                );
              }
            }
            self.state.update(Message::SetPreviews { app, previews });
          }
        }
        self.rebuild_entries();
        resize_to = Some(self.desired_size());
      }
      DockAppMessage::Hover(index) => {
        if self.hovered != index {
          // Leaving an item is debounced: growing the window to show an overlay
          // briefly reports a spurious exit that would otherwise oscillate.
          if index.is_none() {
            if self.hovered.is_some() && self.hover_clear_ms == 0 {
              self.hover_clear_ms = HOVER_CLEAR_DEBOUNCE_MS;
            }
            return Task::none();
          }
          self.hover_clear_ms = 0;
          self.hovered = index;
          self.hover_app = index.and_then(|i| self.entries.get(i).map(|e| e.id.clone()));
          self.hover_elapsed = 0;
          self.previews_requested = false;
          self
            .magnify_amount
            .set_target(if index.is_some() { 1.0 } else { 0.0 });
          if index.is_some() {
            self.pointer_away_ms = 0;
          }
          // Refresh immediately so previews can be captured once the timer elapses.
          if let Some(app) = self.hover_app.clone() {
            self.state.update(Message::HoverApp(Some(app)));
          } else {
            self.state.update(Message::HoverApp(None));
          }
        }
      }
      DockAppMessage::Activate(index) => {
        self.menu = None;
        if let Some(entry) = self.entries.get(index).cloned() {
          if entry.running {
            // N-2: focus single window or open the window list (C-7).
            self.apply(Message::ActivateApp(entry.id));
            if self.entries.get(index).is_some_and(|e| e.window_count > 0) {
              // Keep the exposed window list if multiple windows.
            }
          } else {
            // C-1: launch, bounded by the 500ms budget. Track outcome.
            let start = Instant::now();
            let cmds = self.state.update(Message::LaunchApp(entry.id.clone()));
            self.run_commands(cmds);
            let elapsed = start.elapsed().as_millis() as u64;
            self.state.update(Message::LaunchFinished {
              app: entry.id.clone(),
              ok: true,
              elapsed_ms: elapsed,
            });
            self.rebuild_entries();
          }
        }
      }
      DockAppMessage::Press(index) => {
        // A press arms a click; moving far enough turns it into a drag (C-9).
        self.press = Some((index, self.last_pos));
      }
      DockAppMessage::Move(pos) => {
        self.last_pos = pos;
        if let Some((index, start)) = self.press {
          let dx = pos.x - start.x;
          let dy = pos.y - start.y;
          if !self.drag_active && (dx * dx + dy * dy) > 12.0 * 12.0 {
            if let Some(entry) = self.entries.get(index).cloned() {
              // Begin a drag through the core drag state machine.
              self.apply(Message::DragStart {
                app: entry.id.clone(),
                from: index,
                pinned: entry.pinned,
              });
              self.drag_active = true;
              self.menu = None;
            }
          }
          if self.drag_active {
            // Report which slot the pointer is over (drop target feedback).
            let pinned_count = self.state.pinned.len();
            let idx = self.tile_index_at(pos);
            match idx {
              Some(i) => self.apply(Message::DragHover {
                index: i,
                pinned_count,
              }),
              None => self.apply(Message::DragHoverNone),
            }
          }
        }
      }
      DockAppMessage::Release(index) => {
        self.press = None;
        if self.drag_active {
          self.drag_active = false;
          self.apply(Message::DragDrop);
        } else {
          // No drag: treat as a click.
          return self.update(DockAppMessage::Activate(index));
        }
      }
      DockAppMessage::ReleaseAny => {
        self.press = None;
        if self.drag_active {
          self.drag_active = false;
          self.apply(Message::DragDrop);
        }
      }
      DockAppMessage::NewWindow(index) => {
        if let Some(entry) = self.entries.get(index).cloned() {
          self.apply(Message::LaunchApp(entry.id));
        }
      }
      DockAppMessage::OpenMenu(index) => {
        if let Some(entry) = self.entries.get(index).cloned() {
          self.menu = Some((
            entry.id.clone(),
            menu::app_menu(&entry.id, &entry.name, entry.pinned),
          ));
        }
      }
      DockAppMessage::MenuAction { app, action } => {
        self.menu = None;
        self.apply(menu::message_for(action, &app));
      }
      DockAppMessage::PreviewFocus(id) => self.apply(Message::PreviewFocus(id)),
      DockAppMessage::PreviewMinimize(id) => self.apply(Message::PreviewMinimize(id)),
      DockAppMessage::WindowActivated(id) => self.apply(Message::WindowActivated(id)),
      DockAppMessage::WindowMinimized(id) => self.apply(Message::WindowMinimized(id)),
      DockAppMessage::TrayActivated(id) => self.apply(Message::TrayActivated(id)),
      DockAppMessage::WorkspaceSelected(id) => self.apply(Message::SelectWorkspace(id)),
      DockAppMessage::Key(key) => {
        use iced::keyboard::key::Named;
        use iced::keyboard::Key;
        let len = self.entries.len();
        if let Key::Named(named) = key {
          match named {
            Named::ArrowLeft => {
              let next = match self.focus {
                Some(i) if i > 0 => i - 1,
                Some(_) => len.saturating_sub(1),
                None => len.saturating_sub(1),
              };
              if len > 0 {
                self.focus = Some(next);
              }
            }
            Named::ArrowRight => {
              let next = match self.focus {
                Some(i) if i + 1 < len => i + 1,
                _ => 0,
              };
              if len > 0 {
                self.focus = Some(next);
              }
            }
            Named::Home => self.focus = if len > 0 { Some(0) } else { None },
            Named::End => self.focus = if len > 0 { Some(len - 1) } else { None },
            Named::Enter | Named::Space => {
              if self.state.switcher.open {
                self.apply(Message::SwitcherConfirm);
              } else if let Some(i) = self.focus {
                return self.update(DockAppMessage::Activate(i));
              }
            }
            Named::Escape => {
              if self.state.switcher.open {
                self.apply(Message::SwitcherCancel);
              } else {
                self.focus = None;
                self.menu = None;
              }
            }
            Named::Tab => {
              // N-3 app switcher: Tab opens it, further Tabs cycle windows.
              if self.state.switcher.open {
                self.apply(Message::SwitcherNext);
              } else {
                self.apply(Message::SwitcherOpen);
              }
            }
            _ => {}
          }
        }
      }
      DockAppMessage::PointerOver(over) => {
        self.pointer_inside = over;
        if over {
          self.pointer_away_ms = 0;
          self.visible = true;
        } else {
          // The pointer left the dock window entirely: drop hover now.
          self.hovered = None;
          self.hover_app = None;
          self.hover_elapsed = 0;
          self.hover_clear_ms = 0;
          self.magnify_amount.set_target(0.0);
          self.state.update(Message::HoverApp(None));
        }
      }
      DockAppMessage::WindowResized(size) => {
        self.size = size;
      }
    }

    let mut tasks = Vec::new();
    // Keep the window sized to its content (including any overlay space) and
    // pinned to the configured edge (C-5).
    let target = resize_to.unwrap_or_else(|| self.desired_size());
    let size_changed = (target.width - self.size.width).abs() > 0.5
      || (target.height - self.size.height).abs() > 0.5;
    if size_changed {
      self.size = target;
      if let Some(id) = self.window {
        tasks.push(iced::window::resize(id, target));
      }
    }
    if let Some(id) = self.window {
      // Always re-place when the size changed or when the monitor became known
      // / changed (MonitorSize resets `placed_at`).
      if let Some(point) = self.edge_position(target) {
        if size_changed || self.placed_at != Some(point) {
          self.placed_at = Some(point);
          tasks.push(iced::window::move_to(id, point));
        }
      }
    }
    Task::batch(tasks)
  }

  /// The window position for the configured dock position on the monitor
  /// (C-5), in logical pixels relative to the monitor's top-left.
  fn edge_position(&self, window: iced::Size) -> Option<iced::Point> {
    let screen = self.monitor?;
    let pos = dock_core::layout::position_from_config(&self.state.config);
    Some(match pos {
      Position::Edge(Edge::Bottom)
      | Position::Corner(Corner::BottomLeft)
      | Position::Corner(Corner::BottomRight) => iced::Point::new(
        ((screen.width - window.width) / 2.0).max(0.0),
        (screen.height - window.height).max(0.0),
      ),
      Position::Edge(Edge::Top)
      | Position::Corner(Corner::TopLeft)
      | Position::Corner(Corner::TopRight) => {
        iced::Point::new(((screen.width - window.width) / 2.0).max(0.0), 0.0)
      }
      Position::Edge(Edge::Left) => iced::Point::new(0.0, 0.0),
      Position::Edge(Edge::Right) => iced::Point::new((screen.width - window.width).max(0.0), 0.0),
    })
  }
  /// Whether the compact chrome row (workspaces / tray / clock or battery)
  /// has anything to show.
  fn has_chrome(&self) -> bool {
    build_workspaces(&self.state).len() > 1
      || !self.state.tray.is_empty()
      || build_widgets(&self.state)
        .iter()
        .any(|w| matches!(w, WidgetView::Clock { .. } | WidgetView::Battery { .. }))
  }

  /// The dock's desired window size, derived from the entries and icon size.
  fn desired_size(&self) -> iced::Size {
    // While auto-hidden, the window is a thin strip at the edge that catches
    // pointer hover to reveal the dock again (C-4).
    if !self.visible {
      let w = self.monitor.map(|m| m.width).unwrap_or(480.0).max(160.0);
      return iced::Size::new(w.min(1280.0), dock_core::layout::TRIGGER_BAND as f32 + 2.0);
    }
    let cfg = &self.state.config;
    let icon = cfg.appearance.icon_size as f32;
    let spacing = cfg.appearance.spacing as f32;
    let n = self.entries.len();
    // Base icon row width.
    let base_w = n.max(1) as f32 * icon.max(28.0) + n.saturating_sub(1) as f32 * spacing;
    // Reserve horizontal room for hover magnification (worst case: the middle
    // icon is hovered, growing the row).
    let magnified_w = if n > 0 {
      let sizes =
        dock_core::animation::magnify_sizes_with_amount(n, Some(n / 2), self.magnify, 1.0);
      let row: f32 = sizes.iter().map(|s| (*s as f32).max(28.0)).sum();
      row + n.saturating_sub(1) as f32 * spacing
    } else {
      0.0
    };
    let icons_w = base_w.max(magnified_w);
    let header_w = if self.has_chrome() {
      header_width(&self.state, icon)
    } else {
      0.0
    };
    let mut width = icons_w.max(header_w).max(140.0) + 2.0 * PILL_PAD_H + 2.0 * WINDOW_PAD;
    if self.entries.is_empty() {
      width = width.max(360.0);
    }
    if let Some(screen) = self.monitor {
      width = width.min(screen.width.max(160.0));
    }
    // Vertical budget: chrome row (when shown), gap, the tallest an icon can
    // grow on hover (1.5x) plus the running dot, pill padding and window
    // padding. Overlays (previews etc.) add height above the pill.
    let chrome_h = if self.has_chrome() {
      CHROME_HEIGHT + CHROME_GAP
    } else {
      0.0
    };
    let icons_h = icon * 1.5 + 9.0;
    let mut height = chrome_h + icons_h + 2.0 * PILL_PAD_V + 2.0 * WINDOW_PAD;
    height += self.overlay_height();
    iced::Size::new(width, height)
  }

  /// Extra height needed above the dock pill for the current overlay (previews
  /// C-6 and the exposed window list C-7).
  fn overlay_height(&self) -> f32 {
    let mut h: f32 = 0.0;
    if self.state.exposed_app.is_none() {
      if let Some(app) = &self.hover_app {
        if let Some(previews) = self.state.previews.get(app) {
          if !previews.is_empty() && self.hover_elapsed >= PREVIEW_DELAY_MS {
            // Thumbnail 100px + title/control rows + padding.
            h = h.max(150.0);
          }
        }
      }
    }
    if let Some(app) = &self.state.exposed_app {
      let n = self.state.windows.iter().filter(|w| &w.app == app).count();
      if dock_view::window_list_visible(n, true) {
        // One 26px row per window + padding.
        h = h.max(n as f32 * 28.0 + 24.0);
      }
    }
    if let Some((_, items)) = &self.menu {
      h = h.max(items.len() as f32 * 24.0 + 20.0);
    }
    if self.state.switcher.open {
      h = h.max(self.state.switcher.entries.len() as f32 * 26.0 + 28.0);
    }
    if self.state.minimize_anim.is_animating() {
      h = h.max(110.0);
    }
    h
  }

  /// Map a window-local pointer position to the dock entry index whose icon
  /// column it is over (C-9 drag targeting). Mirrors the view's icon layout
  /// (magnified sizes included).
  fn tile_index_at(&self, pos: iced::Point) -> Option<usize> {
    let n = self.entries.len();
    if n == 0 || !self.visible {
      return None;
    }
    let spacing = self.state.config.appearance.spacing as f32;
    let sizes = dock_core::animation::magnify_sizes_with_amount(
      n,
      self.hovered,
      self.magnify,
      self.magnify_amount.value,
    );
    let widths: Vec<f32> = sizes.iter().map(|s| (*s as f32).max(28.0)).collect();
    let row_w: f32 = widths.iter().sum::<f32>() + (n - 1) as f32 * spacing;
    let start = (self.size.width - row_w) / 2.0;
    let mut x = start;
    for (i, w) in widths.iter().enumerate() {
      if pos.x >= x && pos.x <= x + *w {
        return Some(i);
      }
      x += *w + spacing;
    }
    None
  }

  /// The current dock theme, colors included (U-1).
  fn dock_theme(&self) -> DockTheme {
    DockTheme::resolve(&self.state.config.appearance.theme)
  }

  pub fn view(&self) -> Element<'_, DockAppMessage> {
    if !self.visible {
      // Auto-hidden: a thin transparent strip at the edge that still catches
      // pointer hover to reveal the dock (C-4).
      let strip = container(Space::new().width(Length::Fill).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill);
      return mouse_area(strip)
        .on_enter(DockAppMessage::PointerOver(true))
        .into();
    }
    let theme = self.dock_theme();
    let bg = rgba(theme.background);
    let accent = rgba(theme.accent);
    let fg = rgba(theme.foreground);
    let icon = self.magnify.base_size;
    let spacing = self.state.config.appearance.spacing as f32;

    let sizes = dock_core::animation::magnify_sizes_with_amount(
      self.entries.len(),
      self.hovered,
      self.magnify,
      self.magnify_amount.value,
    );

    // --- Icon row ---------------------------------------------------------
    let mut icons = row![].spacing(spacing).align_y(Alignment::End);
    // Drop-slot highlight while dragging (C-9).
    let drop_slot = match self.state.drag.target {
      Some(dock_core::drag::DropTarget::PinnedSlot(i)) => Some(i),
      _ => None,
    };
    for (i, entry) in self.entries.iter().enumerate() {
      let size = sizes.get(i).copied().unwrap_or(icon) as f32;
      let focused = self.focus == Some(i) || drop_slot == Some(i);
      let tile = self.view_entry(i, entry, size, focused, accent, fg);
      icons = icons.push(tile);
    }

    // --- Chrome row: workspace dots (left) + clock/tray tiles (right) ------
    let workspaces = build_workspaces(&self.state);
    let tray = crate::build_tray(&self.state);
    let widgets: Vec<WidgetView> = build_widgets(&self.state);
    let muted = Color::from_rgba(fg.r, fg.g, fg.b, 0.68);

    let mut chrome = row![].spacing(CHROME_GAP).align_y(Alignment::Center);
    if workspaces.len() > 1 {
      for ws in &workspaces {
        let id = ws.id;
        let current = ws.current;
        let dot_w = if current { 18.0 } else { 6.0 };
        let dot = container(
          Space::new()
            .width(Length::Fixed(dot_w))
            .height(Length::Fixed(6.0)),
        )
        .style(move |_: &iced::Theme| container::Style {
          background: Some(iced::Background::Color(if current {
            accent
          } else {
            Color::from_rgba(fg.r, fg.g, fg.b, 0.28)
          })),
          border: iced::Border {
            radius: 3.0.into(),
            ..Default::default()
          },
          ..Default::default()
        });
        let btn = iced::widget::button(dot)
          .padding([8, 4])
          .on_press(DockAppMessage::WorkspaceSelected(id))
          .style(|_: &iced::Theme, status| {
            let hovered = matches!(status, iced::widget::button::Status::Hovered);
            iced::widget::button::Style {
              background: Some(iced::Background::Color(if hovered {
                Color::from_rgba(1.0, 1.0, 1.0, 0.06)
              } else {
                Color::TRANSPARENT
              })),
              border: iced::Border {
                radius: 6.0.into(),
                ..Default::default()
              },
              ..Default::default()
            }
          });
        chrome = chrome.push(
          tooltip(btn, text(ws.name.clone()).size(11), tooltip::Position::Top)
            .style(overlay_panel_style)
            .padding(4),
        );
      }
    }
    chrome = chrome.push(Space::new().width(Length::Fill));

    // Right cluster: battery, clock, then tray tiles separated by a divider.
    for w in &widgets {
      match w {
        WidgetView::Battery { label, .. } => {
          chrome = chrome.push(text(label.clone()).size(11).color(muted));
        }
        WidgetView::Clock { text: t } => {
          chrome = chrome.push(text(t.clone()).size(12).color(muted));
        }
        // Quick toggles are surfaced via the plugin API, not as dock chrome.
        WidgetView::QuickToggles { .. } => {}
      }
    }
    if !tray.is_empty() {
      chrome = chrome.push(
        container(
          Space::new()
            .width(Length::Fixed(1.0))
            .height(Length::Fixed(14.0)),
        )
        .style(|_: &iced::Theme| container::Style {
          background: Some(iced::Background::Color(Color::from_rgba(
            1.0, 1.0, 1.0, 0.12,
          ))),
          ..Default::default()
        }),
      );
      for item in tray {
        let name = tray_label(&item.title, &item.id);
        let initial: String = name.chars().next().unwrap_or('T').to_uppercase().collect();
        let id = item.id.clone();
        let tip = if item.title.trim().is_empty() || item.title == item.id {
          item.id.clone()
        } else {
          item.title.clone()
        };
        let chip = iced::widget::button(text(initial).size(10).color(muted))
          .width(Length::Fixed(TRAY_TILE))
          .height(Length::Fixed(TRAY_TILE))
          .padding(0)
          .on_press(DockAppMessage::TrayActivated(id))
          .style(move |_: &iced::Theme, status| {
            let hovered = matches!(status, iced::widget::button::Status::Hovered);
            iced::widget::button::Style {
              background: Some(iced::Background::Color(Color::from_rgba(
                1.0,
                1.0,
                1.0,
                if hovered { 0.14 } else { 0.07 },
              ))),
              text_color: muted,
              border: iced::Border {
                radius: 6.0.into(),
                ..Default::default()
              },
              ..Default::default()
            }
          });
        chrome = chrome.push(
          tooltip(chip, text(tip).size(10), tooltip::Position::Top)
            .style(overlay_panel_style)
            .padding(4),
        );
      }
    }

    // --- Content: chrome row + icon row (or an empty-state hint) -----------
    let body: Element<'_, DockAppMessage> = if self.entries.is_empty() {
      column![
        text("No apps pinned")
          .size(13)
          .color(Color::from_rgba(fg.r, fg.g, fg.b, 0.85)),
        text("Launch an app or pin one to the dock")
          .size(11)
          .color(Color::from_rgba(fg.r, fg.g, fg.b, 0.55)),
      ]
      .spacing(2)
      .align_x(Alignment::Center)
      .into()
    } else {
      icons.into()
    };

    let chrome_el: Option<Element<'_, DockAppMessage>> = self.has_chrome().then(|| {
      container(chrome)
        .width(Length::Fill)
        .height(Length::Fixed(CHROME_HEIGHT))
        .align_y(Alignment::Center)
        .into()
    });

    let mut content_col = column![].spacing(CHROME_GAP).align_x(Alignment::Center);
    if let Some(c) = chrome_el {
      content_col = content_col.push(c);
    }
    content_col = content_col.push(container(body).padding([4, 0]));
    let content = content_col;

    // Glass pill: translucent background, hairline border, soft shadow.
    let opacity = self.state.config.appearance.transparency.clamp(0.5, 1.0);
    let pill_bg = Color::from_rgba(bg.r, bg.g, bg.b, (bg.a * opacity).max(0.92));
    let pill =
      container(content)
        .padding([PILL_PAD_V, PILL_PAD_H])
        .style(move |_: &iced::Theme| container::Style {
          background: Some(iced::Background::Color(pill_bg)),
          border: iced::Border {
            radius: PILL_RADIUS.into(),
            width: 1.0,
            color: Color::from_rgba(1.0, 1.0, 1.0, 0.10),
          },
          ..Default::default()
        });

    let mut layers: Vec<Element<'_, DockAppMessage>> = Vec::new();

    // --- Overlays above the dock ------------------------------------------
    // Previews (C-6) when hovering a running app, unless its window list is
    // already exposed (C-7).
    if self.state.exposed_app.is_none() {
      if let Some(app) = &self.hover_app {
        if let Some(previews) = self.state.previews.get(app) {
          if !previews.is_empty() && self.hover_elapsed >= PREVIEW_DELAY_MS {
            let preview_el = owned_preview_list(previews, &self.preview_handles);
            layers.push(container(preview_el).padding([0, 8]).into());
          }
        }
      }
    }

    // Exposed window list (C-7).
    if let Some(app) = &self.state.exposed_app {
      let wins: Vec<(u64, String)> = self
        .state
        .windows
        .iter()
        .filter(|w| &w.app == app)
        .map(|w| (w.id, w.title.clone()))
        .collect();
      if dock_view::window_list_visible(wins.len(), true) {
        let wl = owned_window_list(&wins);
        layers.push(container(wl).padding([0, 8]).into());
      }
    }

    // Context menu (S-1).
    if let Some((app, items)) = &self.menu {
      let menu_el = owned_context_menu(items, app.clone());
      layers.push(
        container(opaque(menu_el))
          .width(Length::Fill)
          .align_x(Alignment::Center)
          .padding([0, 8])
          .into(),
      );
    }

    // Minimize/unminimize animation (N-4): a box scaling from the window size
    // toward the dock item (minimize) or back out (restore).
    if self.state.minimize_anim.is_animating() {
      let anim = &self.state.minimize_anim;
      let box_size = dock_view::minimize_box_size(anim.eased(), 140.0, 18.0);
      let box_el: Element<'_, DockAppMessage> = container(
        Space::new()
          .width(Length::Fixed(box_size))
          .height(Length::Fixed(box_size * 0.7)),
      )
      .style(|_: &iced::Theme| container::Style {
        background: Some(iced::Background::Color(Color::from_rgba(
          0.35, 0.5, 0.85, 0.75,
        ))),
        border: iced::Border {
          radius: 8.0.into(),
          ..Default::default()
        },
        ..Default::default()
      })
      .into();
      layers.push(
        container(box_el)
          .width(Length::Fill)
          .align_x(Alignment::Center)
          .into(),
      );
    }

    // App switcher overlay (N-3).
    if self.state.switcher.open {
      let sw = &self.state.switcher;
      let mut col = column![].spacing(2).padding(6).width(Length::Fixed(320.0));
      for (i, e) in sw.entries.iter().enumerate() {
        let label = format!("{} — {}", e.app, e.title);
        let selected = i == sw.index;
        let row_el: Element<'_, DockAppMessage> =
          container(text(label).size(12).color(if selected {
            Color::WHITE
          } else {
            Color::from_rgba(0.85, 0.87, 0.92, 1.0)
          }))
          .width(Length::Fill)
          .padding([4, 8])
          .style(move |_: &iced::Theme| container::Style {
            background: if selected {
              Some(iced::Background::Color(Color::from_rgba(
                0.35, 0.5, 0.85, 0.6,
              )))
            } else {
              None
            },
            border: iced::Border {
              radius: 6.0.into(),
              ..Default::default()
            },
            ..Default::default()
          })
          .into();
        col = col.push(row_el);
      }
      let panel = container(col).style(overlay_panel_style);
      layers.push(
        container(opaque(panel))
          .width(Length::Fill)
          .align_x(Alignment::Center)
          .padding([0, 8])
          .into(),
      );
    }

    // --- Root: overlay area on top, pill pinned to the bottom ----------------
    let overlay_area = container(column(layers).align_x(Alignment::Center).spacing(4))
      .width(Length::Fill)
      .height(Length::Fixed(self.overlay_height().max(0.1)))
      .align_x(Alignment::Center)
      .align_y(Alignment::End);

    let root = column![overlay_area, pill]
      .width(Length::Fill)
      .align_x(Alignment::Center)
      .spacing(0);

    mouse_area(
      container(root)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::End)
        .padding(WINDOW_PAD),
    )
    .on_enter(DockAppMessage::PointerOver(true))
    .on_exit(DockAppMessage::PointerOver(false))
    .on_move(DockAppMessage::Move)
    .on_release(DockAppMessage::ReleaseAny)
    .into()
  }

  /// Render a single dock entry (icon + running dot + badge).
  fn view_entry(
    &self,
    i: usize,
    entry: &DockEntryView,
    size: f32,
    focused: bool,
    accent: Color,
    fg: Color,
  ) -> Element<'_, DockAppMessage> {
    // Resolve the icon: cache hit, or a letter-tile fallback.
    let handle = entry
      .icon_path
      .as_ref()
      .and_then(|p| self.icon_handles.get(p));
    let icon_el: Element<'_, DockAppMessage> = match handle {
      Some(IconHandle::Raster(h)) => image(h.clone())
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .content_fit(iced::ContentFit::Contain)
        .filter_method(image::FilterMethod::Linear)
        .into(),
      Some(IconHandle::Vector(h)) => svg(h.clone())
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .content_fit(iced::ContentFit::Contain)
        .into(),
      None => {
        let initial = entry
          .name
          .chars()
          .next()
          .unwrap_or('?')
          .to_uppercase()
          .to_string();
        container(text(initial).size(size * 0.45).color(fg))
          .width(Length::Fixed(size))
          .height(Length::Fixed(size))
          .center_x(Length::Fixed(size))
          .center_y(Length::Fixed(size))
          .style(move |_: &iced::Theme| container::Style {
            background: Some(iced::Background::Color(Color::from_rgba(
              0.35, 0.38, 0.45, 0.9,
            ))),
            border: iced::Border {
              radius: (size * 0.22).into(),
              ..Default::default()
            },
            ..Default::default()
          })
          .into()
      }
    };

    // Running indicator dot (C-3): a small accent dot under the icon, brighter
    // when one of this app's windows has focus.
    let focused_now = self
      .state
      .focused_window
      .and_then(|f| self.state.windows.iter().find(|w| w.id == f))
      .is_some_and(|w| w.app == entry.id);
    let indicator: Element<'_, DockAppMessage> = if entry.running {
      let dot = if focused_now { 5.0 } else { 4.0 };
      container(
        Space::new()
          .width(Length::Fixed(dot))
          .height(Length::Fixed(dot)),
      )
      .style(move |_: &iced::Theme| container::Style {
        background: Some(iced::Background::Color(if focused_now {
          accent
        } else {
          Color::from_rgba(accent.r, accent.g, accent.b, 0.55)
        })),
        border: iced::Border {
          radius: 2.0.into(),
          ..Default::default()
        },
        ..Default::default()
      })
      .into()
    } else {
      Space::new()
        .width(Length::Fixed(4.0))
        .height(Length::Fixed(4.0))
        .into()
    };

    // Badge count (S-3) as a small pill.
    let badge: Element<'_, DockAppMessage> = if entry.badge > 0 {
      container(text(entry.badge.to_string()).size(9).color(Color::WHITE))
        .padding([0, 4])
        .style(|_: &iced::Theme| container::Style {
          background: Some(iced::Background::Color(Color::from_rgb(0.9, 0.2, 0.25))),
          border: iced::Border {
            radius: 8.0.into(),
            ..Default::default()
          },
          ..Default::default()
        })
        .into()
    } else {
      Space::new()
        .width(Length::Fixed(0.0))
        .height(Length::Fixed(0.0))
        .into()
    };

    // A rounded tile behind the icon: a soft highlight on hover (or when
    // keyboard-focused / drop-targeted).
    let hovered = self.hovered == Some(i);
    let tile_bg = if focused {
      Some(Color::from_rgba(1.0, 1.0, 1.0, 0.14))
    } else if hovered {
      Some(Color::from_rgba(1.0, 1.0, 1.0, 0.08))
    } else {
      None
    };
    let tile = container(icon_el)
      .width(Length::Fixed(size.max(28.0)))
      .height(Length::Fixed(size))
      .center_x(Length::Fixed(size.max(28.0)))
      .center_y(Length::Fixed(size))
      .style(move |_: &iced::Theme| container::Style {
        background: tile_bg.map(iced::Background::Color),
        border: iced::Border {
          radius: (size * 0.24).into(),
          ..Default::default()
        },
        ..Default::default()
      });

    let mut cell = column![tile].spacing(3).align_x(Alignment::Center);
    cell = cell.push(indicator);

    // A notification badge floats at the top-right of the cell (S-3).
    let entry_el: Element<'_, DockAppMessage> = if entry.badge > 0 {
      stack(vec![
        cell.into(),
        container(badge)
          .width(Length::Fixed(size.max(28.0)))
          .align_x(Alignment::End)
          .into(),
      ])
      .into()
    } else {
      cell.into()
    };

    let _ = fg;
    mouse_area(
      container(entry_el)
        .width(Length::Fixed(size.max(28.0)))
        .height(Length::Fixed(size + 10.0))
        .center_x(Length::Fixed(size.max(28.0)))
        .align_y(Alignment::End),
    )
    .on_press(DockAppMessage::Press(i))
    .on_release(DockAppMessage::Release(i))
    .on_middle_press(DockAppMessage::NewWindow(i))
    .on_right_press(DockAppMessage::OpenMenu(i))
    .on_enter(DockAppMessage::Hover(Some(i)))
    .on_exit(DockAppMessage::Hover(None))
    .into()
  }
}

// --- Owned overlay renderers --------------------------------------------------
//
// The shared `dock_view` helpers borrow their input slices, which does not fit
// the dock's `view(&self)` lifetime (overlays are built from local snapshots
// of state). These variants clone what they need so the returned element owns
// its data.

/// Render the hover previews with focus/minimize controls (C-6).
fn owned_preview_list(
  previews: &[dock_core::preview::Preview],
  handles: &HashMap<u64, image::Handle>,
) -> Element<'static, DockAppMessage> {
  let mut items = row![].spacing(8);
  for preview in previews {
    let mut card = column![].spacing(4).align_x(Alignment::Center);
    if let Some(handle) = handles.get(&preview.window) {
      card = card.push(image(handle.clone()).width(Length::Fixed(160.0)));
    }
    let title = text(preview.title.clone())
      .size(11)
      .color(Color::from_rgba(0.92, 0.93, 0.96, 1.0));
    let focus = iced::widget::button(title)
      .width(Length::Fill)
      .padding([3, 8])
      .on_press(DockAppMessage::PreviewFocus(preview.window))
      .style(panel_button_style);
    let minimize = iced::widget::button(
      text("–")
        .size(11)
        .color(Color::from_rgba(0.92, 0.93, 0.96, 1.0)),
    )
    .padding([3, 8])
    .on_press(DockAppMessage::PreviewMinimize(preview.window))
    .style(panel_button_style);
    let controls = row![focus, minimize].spacing(4).align_y(Alignment::Center);
    items = items.push(
      container(
        column![card, controls]
          .spacing(4)
          .align_x(Alignment::Center),
      )
      .padding(6)
      .style(overlay_panel_style),
    );
  }
  container(items).padding(8).into()
}

/// Render the exposed window list (C-7).
fn owned_window_list(windows: &[(u64, String)]) -> Element<'static, DockAppMessage> {
  let mut items = column![].spacing(4).padding(8).width(Length::Fixed(360.0));
  for (id, title) in windows {
    let focus = iced::widget::button(
      text(title.clone())
        .size(12)
        .color(Color::from_rgba(0.92, 0.93, 0.96, 1.0)),
    )
    .width(Length::Fill)
    .padding([5, 10])
    .on_press(DockAppMessage::WindowActivated(*id))
    .style(panel_button_style);
    let minimize = iced::widget::button(
      text("–")
        .size(12)
        .color(Color::from_rgba(0.92, 0.93, 0.96, 1.0)),
    )
    .padding([5, 10])
    .on_press(DockAppMessage::WindowMinimized(*id))
    .style(panel_button_style);
    items = items.push(row![focus, minimize].spacing(4).align_y(Alignment::Center));
  }
  container(items)
    .width(Length::Fixed(360.0))
    .style(overlay_panel_style)
    .into()
}

/// Dark translucent panel style used by the dock's overlays.
fn overlay_panel_style(_: &iced::Theme) -> container::Style {
  container::Style {
    background: Some(iced::Background::Color(Color::from_rgba(
      0.09, 0.09, 0.12, 0.96,
    ))),
    border: iced::Border {
      radius: 10.0.into(),
      width: 1.0,
      color: Color::from_rgba(1.0, 1.0, 1.0, 0.10),
    },
    shadow: iced::Shadow {
      color: Color::from_rgba(0.0, 0.0, 0.0, 0.4),
      offset: iced::Vector::new(0.0, 2.0),
      blur_radius: 12.0,
    },
    ..Default::default()
  }
}

/// Subtle dark button style used by overlay rows.
fn panel_button_style(
  _: &iced::Theme,
  status: iced::widget::button::Status,
) -> iced::widget::button::Style {
  let hovered = matches!(status, iced::widget::button::Status::Hovered);
  iced::widget::button::Style {
    background: Some(iced::Background::Color(if hovered {
      Color::from_rgba(0.35, 0.5, 0.85, 0.30)
    } else {
      Color::from_rgba(1.0, 1.0, 1.0, 0.05)
    })),
    text_color: Color::from_rgba(0.92, 0.93, 0.96, 1.0),
    border: iced::Border {
      radius: 6.0.into(),
      ..Default::default()
    },
    ..Default::default()
  }
}

/// Render the context menu (S-1).
fn owned_context_menu(items: &[MenuItem], app: String) -> Element<'static, DockAppMessage> {
  // Explicit width from the longest label so the menu never collapses.
  let longest = items
    .iter()
    .map(|i| i.label.chars().count())
    .max()
    .unwrap_or(8);
  let menu_w = (longest as f32 * 7.0 + 30.0).max(120.0);
  let mut col = column![].spacing(1).padding(4).width(Length::Fixed(menu_w));
  for item in items {
    let action = item.action;
    let app = app.clone();
    let label = item.label.clone();
    let btn = iced::widget::button(
      text(label)
        .size(12)
        .color(Color::from_rgba(0.92, 0.93, 0.96, 1.0)),
    )
    .padding([5, 10])
    .width(Length::Fill)
    .on_press(DockAppMessage::MenuAction { app, action })
    .style(|_: &iced::Theme, status| {
      let hovered = matches!(status, iced::widget::button::Status::Hovered);
      iced::widget::button::Style {
        background: Some(iced::Background::Color(if hovered {
          Color::from_rgba(0.35, 0.5, 0.85, 0.35)
        } else {
          Color::TRANSPARENT
        })),
        text_color: Color::from_rgba(0.92, 0.93, 0.96, 1.0),
        border: iced::Border {
          radius: 5.0.into(),
          ..Default::default()
        },
        ..Default::default()
      }
    });
    col = col.push(btn);
  }
  container(col)
    .style(|_: &iced::Theme| container::Style {
      background: Some(iced::Background::Color(Color::from_rgba(
        0.09, 0.09, 0.12, 0.98,
      ))),
      border: iced::Border {
        radius: 8.0.into(),
        width: 1.0,
        color: Color::from_rgba(1.0, 1.0, 1.0, 0.12),
      },
      shadow: iced::Shadow {
        color: Color::from_rgba(0.0, 0.0, 0.0, 0.4),
        offset: iced::Vector::new(0.0, 2.0),
        blur_radius: 10.0,
      },
      ..Default::default()
    })
    .padding(4)
    .into()
}

/// Build entries with an icon-path cache (avoids repeated theme lookups).
fn build_entries_with_cache(
  state: &AppState,
  cache: &mut HashMap<String, Option<std::path::PathBuf>>,
) -> Vec<DockEntryView> {
  let mut entries = build_entries(state);
  for (entry, raw_id) in entries
    .iter_mut()
    .zip(state.dock_items().iter().map(|d| &d.app.id))
  {
    if !cache.contains_key(raw_id) {
      let resolved = entry
        .icon
        .as_deref()
        .and_then(dock_core::icons::resolve_icon)
        .or_else(|| dock_core::icons::resolve_icon(raw_id));
      cache.insert(raw_id.clone(), resolved);
    }
    if entry.icon_path.is_none() {
      entry.icon_path = cache.get(raw_id).cloned().flatten();
    }
  }
  entries
}

/// A cheap fingerprint of the entries to detect changes without cloning.
fn entries_fingerprint(entries: &[DockEntryView]) -> u64 {
  use std::hash::{Hash, Hasher};
  let mut h = std::collections::hash_map::DefaultHasher::new();
  entries.len().hash(&mut h);
  for e in entries {
    e.id.hash(&mut h);
    e.pinned.hash(&mut h);
    e.running.hash(&mut h);
    e.window_count.hash(&mut h);
    e.badge.hash(&mut h);
    e.icon_path.hash(&mut h);
  }
  h.finish()
}

/// Short label for a tray item (S-2). Tray ids are D-Bus paths such as
/// `:1.96/org/blueman/sni`; pick the most meaningful path segment, skipping
/// generic protocol names, and shorten it with an ellipsis.
fn tray_label(title: &str, id: &str) -> String {
  const GENERIC: [&str; 8] = [
    "statusnotifieritem",
    "notificationitem",
    "statusnotifierwatcher",
    "sni",
    "org",
    "ayatana",
    "kde",
    "freedesktop",
  ];
  let meaningful = |raw: &str| -> Option<String> {
    raw
      .rsplit('/')
      .map(|seg| {
        seg
          .trim_end_matches("_indicator")
          .trim_end_matches("-indicator")
      })
      .find(|seg| {
        let l = seg.to_lowercase();
        !seg.is_empty()
          && !seg.starts_with(':')
          && !seg.starts_with("org.kde.StatusNotifierItem")
          && !GENERIC.contains(&l.as_str())
      })
      .map(|s| s.to_string())
  };
  let name = if !title.trim().is_empty() && title != id {
    Some(title.trim().to_string())
  } else {
    meaningful(id)
  };
  match name {
    Some(n) => {
      let mut chars = n.chars();
      let cap: String = chars
        .next()
        .map(|c| c.to_uppercase().collect::<String>())
        .unwrap_or_default()
        + chars.as_str();
      truncate_ellipsis(&cap, 9)
    }
    None => "Tray".to_string(),
  }
}

fn truncate_ellipsis(s: &str, max: usize) -> String {
  if s.chars().count() <= max {
    s.to_string()
  } else {
    let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
    t.push('\u{2026}');
    t
  }
}

/// Convert a dock-core RGBA tuple into an iced color.
fn rgba(tuple: (u8, u8, u8, u8)) -> Color {
  Color::from_rgba8(tuple.0, tuple.1, tuple.2, tuple.3 as f32 / 255.0)
}

/// Current local wall-clock time as `HH:MM`, falling back to UTC when the
/// system `date` command is unavailable (non-Unix).
fn local_clock_text() -> String {
  #[cfg(unix)]
  {
    if let Ok(out) = std::process::Command::new("date").arg("+%H:%M").output() {
      if out.status.success() {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
          return s;
        }
      }
    }
  }
  let secs = std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .map(|d| d.as_secs())
    .unwrap_or(0);
  format!("{:02}:{:02}", (secs / 3600) % 24, (secs / 60) % 60)
}

/// Build the magnification config from the appearance settings (C-8/U-1).
fn magnify_config_from(config: &Config) -> MagnifyConfig {
  let base = config.appearance.icon_size as f64;
  MagnifyConfig {
    base_size: base,
    max_size: base * 1.5,
    range: 2,
  }
}

/// Estimate the chrome row width (workspace dots on the left, clock/battery
/// and tray tiles on the right) so the dock window fits it without clipping.
fn header_width(state: &AppState, _icon_size: f32) -> f32 {
  let mut left = 0.0;
  let workspaces = build_workspaces(state);
  if workspaces.len() > 1 {
    for ws in &workspaces {
      // Dot (18 active / 6 inactive) + button padding 8 + row spacing 6.
      left += if ws.current { 18.0 } else { 6.0 } + 8.0 + CHROME_GAP;
    }
  }
  let mut right = 0.0;
  for wv in build_widgets(state) {
    let len = match wv {
      WidgetView::Clock { text } => text.chars().count(),
      WidgetView::Battery { label, .. } => label.chars().count(),
      WidgetView::QuickToggles { .. } => 0,
    };
    if len > 0 {
      right += len as f32 * 7.0 + CHROME_GAP;
    }
  }
  if !state.tray.is_empty() {
    // Divider + one tile per tray item.
    right += 1.0 + CHROME_GAP;
    for _ in &state.tray {
      right += TRAY_TILE + CHROME_GAP;
    }
  }
  let total = left + right + CHROME_GAP;
  if total > 0.0 {
    total
  } else if state.tray.is_empty() {
    0.0
  } else {
    TRAY_TILE
  }
}

/// Window settings for the dock overlay: transparent, borderless, always on
/// top, non-resizable, positioned at the configured screen edge (C-5).
pub fn dock_window_settings(config: &Config) -> iced::window::Settings {
  use iced::window::settings::Settings;
  use iced::window::{Level, Position as WinPos};
  let dock_pos = dock_core::layout::position_from_config(config);
  let pos_fn: fn(iced::Size, iced::Size) -> iced::Point = match dock_pos {
    Position::Edge(Edge::Bottom)
    | Position::Corner(Corner::BottomLeft)
    | Position::Corner(Corner::BottomRight) => |screen, window| {
      iced::Point::new(
        ((screen.width - window.width) / 2.0).max(0.0),
        (screen.height - window.height).max(0.0),
      )
    },
    Position::Edge(Edge::Top)
    | Position::Corner(Corner::TopLeft)
    | Position::Corner(Corner::TopRight) => {
      |screen, window| iced::Point::new(((screen.width - window.width) / 2.0).max(0.0), 0.0)
    }
    Position::Edge(Edge::Left) => |_screen, _window| iced::Point::new(0.0, 0.0),
    Position::Edge(Edge::Right) => {
      |screen, window| iced::Point::new((screen.width - window.width).max(0.0), 0.0)
    }
  };
  Settings {
    size: iced::Size::new(480.0, 120.0),
    resizable: false,
    decorations: false,
    transparent: true,
    level: Level::AlwaysOnTop,
    position: WinPos::SpecificWith(pos_fn),
    ..Default::default()
  }
}
