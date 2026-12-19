//! Native Wayland window/output capture via `wlr-screencopy`.
//!
//! Used on wlroots compositors (Sway, Hyprland, river, Wayfire, labwc, ...)
//! to produce thumbnails for the dock's window previews (C-6). The protocol
//! captures a compositor output into a client shared-memory buffer; the output
//! image is converted to RGBA and scaled to the requested thumbnail size.
//!
//! The `wlr-foreign-toplevel` protocol does not expose a window's position, so
//! this captures the **whole output** and returns it scaled. Compositors that
//! do not advertise `zwlr_screencopy_manager_v1` (GNOME, KDE, Cinnamon) are not
//! supported by this path and get `None`, so the backend falls back to the
//! EWMH/XWayland capture.

use dock_platform::Thumbnail;
use std::os::fd::AsFd;
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_output::WlOutput;
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_shm::{self, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;
use wayland_client::{delegate_noop, Connection, Dispatch, QueueHandle, WEnum};
use wayland_protocols_wlr::screencopy::v1::client::{
  zwlr_screencopy_frame_v1::{self, ZwlrScreencopyFrameV1},
  zwlr_screencopy_manager_v1::{self, ZwlrScreencopyManagerV1},
};

/// Try to capture a thumbnail of the first output via `wlr-screencopy`.
///
/// Returns `None` when the compositor does not expose the protocol or the
/// capture fails (so the caller can fall back or report unsupported).
pub fn capture_thumbnail(max_width: u32, max_height: u32) -> Option<Thumbnail> {
  let conn = Connection::connect_to_env().ok()?;
  let (manager, output, shm) = probe(&conn)?;

  // Capture the output; the frame object tells us the buffer format/size.
  let mut backend = CaptureBackend::new();
  let mut queue = conn.new_event_queue::<CaptureBackend>();
  let qh = queue.handle();

  let frame: ZwlrScreencopyFrameV1 = manager.capture_output(0, &output, &qh, ());

  // Roundtrip to receive the `buffer` event describing the required buffer.
  queue.roundtrip(&mut backend).ok()?;
  let (format, width, height, stride) = backend.buffer_desc.take()?;
  // We only handle the 32-bit packed formats the compositor offers us.
  let WEnum::Value(format_value) = format else {
    return None;
  };

  // Create a shared-memory buffer of the required size.
  let size = (stride as usize) * (height as usize);
  let fd = create_shm_fd(size)?;
  let pool = shm.create_pool(fd.as_fd(), size as i32, &qh, ());
  let buffer = pool.create_buffer(
    0,
    width as i32,
    height as i32,
    stride as i32,
    format_value,
    &qh,
    (),
  );

  // Ask the compositor to copy the frame into our buffer, then wait.
  frame.copy(&buffer);
  let _ = conn.flush();
  queue.roundtrip(&mut backend).ok()?;
  if !backend.ready {
    return None;
  }

  // Map the shm buffer and convert its pixels to RGBA.
  let map = map_fd(fd.as_fd(), size)?;
  let data = unsafe { std::slice::from_raw_parts(map, size) };
  let thumb = match format_value {
    wl_shm::Format::Xrgb8888 | wl_shm::Format::Argb8888 => Some(convert_xrgb(
      width, height, stride, data, max_width, max_height,
    )),
    _ => None,
  };
  unsafe { munmap(map as *mut std::ffi::c_void, size) };
  buffer.destroy();
  pool.destroy();
  frame.destroy();
  // The manager is dropped when the connection closes.
  let _ = manager;
  thumb
}

/// Probe the compositor for the screencopy manager, an output and wl_shm.
fn probe(conn: &Connection) -> Option<(ZwlrScreencopyManagerV1, WlOutput, WlShm)> {
  let mut queue = conn.new_event_queue::<ProbeState>();
  let qh = queue.handle();

  // Bind globals via a registry roundtrip.
  let mut state = ProbeState::new();
  conn.display().get_registry(&qh, ());
  queue.roundtrip(&mut state).ok()?;

  let manager = state.manager?;
  let output = state.output?;
  let shm = state.shm?;
  Some((manager, output, shm))
}

struct ProbeState {
  manager: Option<ZwlrScreencopyManagerV1>,
  output: Option<WlOutput>,
  shm: Option<WlShm>,
}

impl ProbeState {
  fn new() -> Self {
    Self {
      manager: None,
      output: None,
      shm: None,
    }
  }
}

impl Dispatch<WlRegistry, ()> for ProbeState {
  fn event(
    state: &mut Self,
    registry: &WlRegistry,
    event: wayland_client::protocol::wl_registry::Event,
    _data: &(),
    _conn: &Connection,
    qh: &QueueHandle<Self>,
  ) {
    if let wayland_client::protocol::wl_registry::Event::Global {
      name,
      interface,
      version,
    } = event
    {
      match interface.as_str() {
        "zwlr_screencopy_manager_v1" => {
          state.manager = Some(registry.bind(name, version.min(3), qh, ()));
        }
        "wl_output" if state.output.is_none() => {
          state.output = Some(registry.bind(name, version.min(4), qh, ()));
        }
        "wl_shm" => {
          state.shm = Some(registry.bind(name, version.min(1), qh, ()));
        }
        _ => {}
      }
    }
  }
}

delegate_noop!(ProbeState: ignore WlOutput);
delegate_noop!(ProbeState: ignore WlShm);

impl Dispatch<ZwlrScreencopyManagerV1, ()> for ProbeState {
  fn event(
    _state: &mut Self,
    _manager: &ZwlrScreencopyManagerV1,
    _event: zwlr_screencopy_manager_v1::Event,
    _data: &(),
    _conn: &Connection,
    _qh: &QueueHandle<Self>,
  ) {
  }
}

/// State for the frame capture.
struct CaptureBackend {
  buffer_desc: Option<(WEnum<wl_shm::Format>, u32, u32, u32)>,
  ready: bool,
}

impl CaptureBackend {
  fn new() -> Self {
    Self {
      buffer_desc: None,
      ready: false,
    }
  }
}

impl Dispatch<ZwlrScreencopyManagerV1, ()> for CaptureBackend {
  fn event(
    _state: &mut Self,
    _manager: &ZwlrScreencopyManagerV1,
    _event: zwlr_screencopy_manager_v1::Event,
    _data: &(),
    _conn: &Connection,
    _qh: &QueueHandle<Self>,
  ) {
  }
}

impl Dispatch<ZwlrScreencopyFrameV1, ()> for CaptureBackend {
  fn event(
    state: &mut Self,
    _frame: &ZwlrScreencopyFrameV1,
    event: zwlr_screencopy_frame_v1::Event,
    _data: &(),
    _conn: &Connection,
    _qh: &QueueHandle<Self>,
  ) {
    match event {
      zwlr_screencopy_frame_v1::Event::Buffer {
        format,
        width,
        height,
        stride,
      } => {
        state.buffer_desc = Some((format, width, height, stride));
      }
      zwlr_screencopy_frame_v1::Event::Ready { .. } => {
        state.ready = true;
      }
      zwlr_screencopy_frame_v1::Event::Failed => {
        state.ready = false;
      }
      _ => {}
    }
  }
}

delegate_noop!(CaptureBackend: ignore WlBuffer);
delegate_noop!(CaptureBackend: ignore WlShmPool);

/// Convert an XRGB/ARGB (32-bit, little-endian BGRX) buffer to RGBA and scale
/// it (nearest-neighbour) into `max_width` x `max_height`.
fn convert_xrgb(
  width: u32,
  height: u32,
  stride: u32,
  data: &[u8],
  max_width: u32,
  max_height: u32,
) -> Thumbnail {
  let out_w = width.min(max_width);
  let out_h = height.min(max_height);
  let mut rgba = Vec::with_capacity((out_w * out_h * 4) as usize);
  let step_x = (width / out_w.max(1)).max(1);
  let step_y = (height / out_h.max(1)).max(1);
  for oy in 0..out_h {
    let sy = oy * step_y;
    for ox in 0..out_w {
      let sx = ox * step_x;
      let idx = (sy * stride + sx * 4) as usize;
      if idx + 3 < data.len() {
        // Little-endian 0xAARRGGBB == bytes [B, G, R, A].
        rgba.push(data[idx + 2]);
        rgba.push(data[idx + 1]);
        rgba.push(data[idx]);
        rgba.push(255);
      } else {
        rgba.extend_from_slice(&[0, 0, 0, 255]);
      }
    }
  }
  Thumbnail {
    width: out_w,
    height: out_h,
    rgba,
  }
}

/// Create an anonymous shared-memory file descriptor of `size` bytes.
fn create_shm_fd(size: usize) -> Option<std::os::fd::OwnedFd> {
  use rustix::fs::{memfd_create, MemfdFlags};
  let fd = memfd_create("dockyrs-thumb", MemfdFlags::CLOEXEC).ok()?;
  let file = std::fs::File::from(fd);
  file.set_len(size as u64).ok()?;
  Some(file.into())
}

fn map_fd(fd: std::os::fd::BorrowedFd<'_>, size: usize) -> Option<*mut u8> {
  use std::os::fd::AsRawFd;
  let len = size as LibcSizeT;
  let ptr = unsafe {
    mmap(
      std::ptr::null_mut(),
      len,
      PROT_READ | PROT_WRITE,
      MAP_SHARED,
      fd.as_raw_fd(),
      0,
    )
  };
  if ptr == MAP_FAILED {
    None
  } else {
    Some(ptr as *mut u8)
  }
}

use std::os::raw::{c_int, c_void};

type LibcSizeT = usize;

const PROT_READ: c_int = 1;
const PROT_WRITE: c_int = 2;
const MAP_SHARED: c_int = 1;
const MAP_FAILED: *mut c_void = !0 as *mut c_void;

extern "C" {
  fn mmap(
    addr: *mut c_void,
    len: LibcSizeT,
    prot: c_int,
    flags: c_int,
    fd: c_int,
    offset: i64,
  ) -> *mut c_void;
  fn munmap(addr: *mut c_void, len: LibcSizeT) -> c_int;
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn converts_xrgb_to_rgba() {
    // One pixel BGRX = B=1, G=2, R=3, X=0.
    let data = [1u8, 2, 3, 0];
    let thumb = convert_xrgb(1, 1, 4, &data, 64, 64);
    assert_eq!(thumb.width, 1);
    assert_eq!(thumb.height, 1);
    assert_eq!(thumb.rgba, vec![3, 2, 1, 255]);
  }

  #[test]
  fn capture_is_safe_without_screencopy() {
    // Must not panic or hang whether or not the compositor supports
    // wlr-screencopy (on Cinnamon this returns None).
    if std::env::var("WAYLAND_DISPLAY").is_err() {
      return;
    }
    let _ = capture_thumbnail(64, 64);
  }
}
