//! `wlr-foreign-toplevel-management` client.
//!
//! A dedicated thread owns a Wayland connection, tracks foreign toplevels
//! (windows) and exposes them as snapshots. On wlroots compositors (Sway,
//! Hyprland, river, Wayfire, labwc, ...) this drives window listing and
//! focus/minimize/close. When the compositor does not advertise the protocol
//! (GNOME, KDE, Cinnamon) `spawn` returns `None`.

use dock_platform::WindowId;
use std::os::fd::AsFd;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::{wl_output, wl_seat};
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
  zwlr_foreign_toplevel_handle_v1::{self, ZwlrForeignToplevelHandleV1},
  zwlr_foreign_toplevel_manager_v1::{self, ZwlrForeignToplevelManagerV1},
};

/// A snapshot of a tracked toplevel.
#[derive(Debug, Clone)]
pub struct Toplevel {
  pub id: WindowId,
  pub title: String,
  pub app_id: String,
  pub minimized: bool,
  pub activated: bool,
}

/// Command sent from the dock to the toplevel thread.
#[derive(Debug)]
enum Command {
  Activate(WindowId),
  SetMinimized(WindowId, bool),
  Close(WindowId),
  Stop,
}

/// Thread-safe control handle for the toplevel thread.
#[derive(Clone)]
pub struct ToplevelHandle {
  toplevels: Arc<Mutex<Vec<Toplevel>>>,
  tx: Sender<Command>,
}

impl ToplevelHandle {
  pub fn toplevels(&self) -> Vec<Toplevel> {
    self.toplevels.lock().unwrap().clone()
  }

  pub fn activate(&self, id: WindowId) {
    let _ = self.tx.send(Command::Activate(id));
  }

  pub fn set_minimized(&self, id: WindowId, minimized: bool) {
    let _ = self.tx.send(Command::SetMinimized(id, minimized));
  }

  pub fn close(&self, id: WindowId) {
    let _ = self.tx.send(Command::Close(id));
  }

  pub fn stop(&self) {
    let _ = self.tx.send(Command::Stop);
  }
}

/// Connect to the Wayland display and start tracking foreign toplevels.
///
/// Returns `None` if the compositor does not expose
/// `zwlr_foreign_toplevel_manager_v1`, so the caller can report the capability
/// as unsupported.
pub fn spawn(events: dock_platform::EventSender) -> Option<ToplevelHandle> {
  let conn = Connection::connect_to_env().ok()?;

  // Bind globals synchronously and check for the manager interface.
  let mut probe = ToplevelBackend::new();
  let mut queue = conn.new_event_queue::<ToplevelBackend>();
  conn.display().get_registry(&queue.handle(), ());
  queue.roundtrip(&mut probe).ok()?;
  probe.manager.as_ref()?;

  let toplevels = probe.toplevels.clone();
  let (tx, rx) = mpsc::channel();

  thread::Builder::new()
    .name("dockyrs-wlr-toplevel".to_string())
    .spawn(move || {
      run_event_loop(conn, probe, rx, events);
    })
    .ok()?;

  Some(ToplevelHandle { toplevels, tx })
}

/// Backend state owned by the toplevel thread.
struct ToplevelBackend {
  toplevels: Arc<Mutex<Vec<Toplevel>>>,
  manager: Option<ZwlrForeignToplevelManagerV1>,
  seat: Option<wayland_client::protocol::wl_seat::WlSeat>,
  next_id: WindowId,
  handles: Vec<(ZwlrForeignToplevelHandleV1, WindowId)>,
}

impl ToplevelBackend {
  fn new() -> Self {
    Self {
      toplevels: Arc::new(Mutex::new(Vec::new())),
      manager: None,
      seat: None,
      next_id: 1,
      handles: Vec::new(),
    }
  }

  /// Find the protocol handle for our window id.
  fn handle_for(&self, id: WindowId) -> Option<ZwlrForeignToplevelHandleV1> {
    self
      .handles
      .iter()
      .find(|(_, w)| *w == id)
      .map(|(h, _)| h.clone())
  }

  fn window_id_for(&self, handle: &ZwlrForeignToplevelHandleV1) -> Option<WindowId> {
    self
      .handles
      .iter()
      .find(|(h, _)| h == handle)
      .map(|(_, w)| *w)
  }
}

fn run_event_loop(
  conn: Connection,
  mut backend: ToplevelBackend,
  rx: mpsc::Receiver<Command>,
  events: dock_platform::EventSender,
) {
  let mut queue = conn.new_event_queue::<ToplevelBackend>();

  loop {
    // Handle commands from the dock first.
    while let Ok(cmd) = rx.try_recv() {
      match cmd {
        Command::Activate(id) => {
          if let (Some(handle), Some(seat)) = (backend.handle_for(id), &backend.seat) {
            handle.activate(seat);
            let _ = conn.flush();
          }
        }
        Command::SetMinimized(id, minimized) => {
          if let Some(handle) = backend.handle_for(id) {
            if minimized {
              handle.set_minimized();
            } else {
              handle.unset_minimized();
            }
            let _ = conn.flush();
          }
        }
        Command::Close(id) => {
          if let Some(handle) = backend.handle_for(id) {
            handle.close();
            let _ = conn.flush();
          }
        }
        Command::Stop => return,
      }
    }

    // Wait for events from the compositor with a short timeout so commands
    // are picked up promptly.
    if let Some(guard) = queue.prepare_read() {
      let fd = conn.as_fd();
      let _ = wait_readable(fd, 50);
      let _ = guard.read();
    }
    let _ = queue.dispatch_pending(&mut backend);
    let _ = &events;
  }
}

/// Poll a file descriptor for readability up to `timeout_ms`.
fn wait_readable(fd: std::os::fd::BorrowedFd<'_>, timeout_ms: i32) -> Result<bool, ()> {
  use std::os::fd::RawFd;
  let raw: RawFd = fd.as_raw_fd();
  let mut pfd = PollFd {
    fd: raw,
    events: POLLIN,
    revents: 0,
  };
  let n = unsafe { poll(&mut pfd, 1, timeout_ms) };
  if n < 0 {
    return Err(());
  }
  Ok(n > 0 && pfd.revents & POLLIN != 0)
}

use std::os::fd::AsRawFd;

const POLLIN: i16 = 0x001;

#[repr(C)]
struct PollFd {
  fd: std::os::fd::RawFd,
  events: i16,
  revents: i16,
}

extern "C" {
  fn poll(fds: *mut PollFd, nfds: u64, timeout: i32) -> i32;
}

// ---- Dispatch impls -------------------------------------------------------

impl Dispatch<WlRegistry, ()> for ToplevelBackend {
  fn event(
    state: &mut Self,
    registry: &WlRegistry,
    event: wl_registry::Event,
    _data: &(),
    _conn: &Connection,
    qh: &QueueHandle<Self>,
  ) {
    if let wl_registry::Event::Global {
      name,
      interface,
      version,
    } = event
    {
      if interface.as_str() == "zwlr_foreign_toplevel_manager_v1" {
        let manager =
          registry.bind::<ZwlrForeignToplevelManagerV1, _, _>(name, version.min(3), qh, ());
        state.manager = Some(manager);
      } else if interface.as_str() == "wl_seat" {
        let seat = registry.bind::<wl_seat::WlSeat, _, _>(name, version.min(7), qh, ());
        state.seat = Some(seat);
      }
    }
  }
}

delegate_noop!(ToplevelBackend: ignore wl_seat::WlSeat);
delegate_noop!(ToplevelBackend: ignore wl_output::WlOutput);

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for ToplevelBackend {
  fn event(
    state: &mut Self,
    _manager: &ZwlrForeignToplevelManagerV1,
    event: zwlr_foreign_toplevel_manager_v1::Event,
    _data: &(),
    _conn: &Connection,
    _qh: &QueueHandle<Self>,
  ) {
    if let zwlr_foreign_toplevel_manager_v1::Event::Toplevel { toplevel } = event {
      let id = state.next_id;
      state.next_id += 1;
      state.handles.push((toplevel, id));
      state.toplevels.lock().unwrap().push(Toplevel {
        id,
        title: String::new(),
        app_id: String::new(),
        minimized: false,
        activated: false,
      });
    }
  }
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for ToplevelBackend {
  fn event(
    state: &mut Self,
    handle: &ZwlrForeignToplevelHandleV1,
    event: zwlr_foreign_toplevel_handle_v1::Event,
    _data: &(),
    _conn: &Connection,
    _qh: &QueueHandle<Self>,
  ) {
    let Some(id) = state.window_id_for(handle) else {
      return;
    };

    match event {
      zwlr_foreign_toplevel_handle_v1::Event::Title { title } => {
        if let Some(t) = state
          .toplevels
          .lock()
          .unwrap()
          .iter_mut()
          .find(|t| t.id == id)
        {
          t.title = title;
        }
      }
      zwlr_foreign_toplevel_handle_v1::Event::AppId { app_id } => {
        if let Some(t) = state
          .toplevels
          .lock()
          .unwrap()
          .iter_mut()
          .find(|t| t.id == id)
        {
          t.app_id = app_id;
        }
      }
      // State arrives as raw enum bytes; values: 0=maximized, 1=minimized,
      // 2=activated, 3=fullscreen.
      zwlr_foreign_toplevel_handle_v1::Event::State { state: bytes } => {
        let mut minimized = false;
        let mut activated = false;
        for byte in bytes {
          match byte {
            1 => minimized = true,
            2 => activated = true,
            _ => {}
          }
        }
        if let Some(t) = state
          .toplevels
          .lock()
          .unwrap()
          .iter_mut()
          .find(|t| t.id == id)
        {
          t.minimized = minimized;
          t.activated = activated;
        }
      }
      zwlr_foreign_toplevel_handle_v1::Event::Closed => {
        state.toplevels.lock().unwrap().retain(|t| t.id != id);
        state.handles.retain(|(_, w)| *w != id);
      }
      _ => {}
    }
  }
}
