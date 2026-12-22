//! The frames of one wlroots output (an extended display on sway or
//! Hyprland), read with wlr-screencopy and pushed into an `appsrc`. The
//! ScreenCast portal of those desktops cannot be told which output to share,
//! so the new output is read directly.
//!
//! Frames are copied only when the output changed (`copy_with_damage`); a
//! still screen is sent again every 200 ms, as `pipewiresrc`'s keepalive
//! does, so the encoder keeps refining it. The reader stops when the
//! `appsrc` is gone.

use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::time::{Duration, Instant};

use gst::glib;
use gst::prelude::*;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_buffer, wl_output, wl_registry, wl_shm, wl_shm_pool};
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};
use wayland_protocols_wlr::screencopy::v1::client::{
    zwlr_screencopy_frame_v1 as frame, zwlr_screencopy_manager_v1 as manager,
};

/// The handle a share carries for an output read this way.
pub(crate) struct WlrOutputSource {
    pub(crate) name: String,
}

/// The shared memory a frame is copied into: its file, pool, buffer and
/// the (format, width, height, stride) it was made for.
type Pool = (
    OwnedFd,
    wl_shm_pool::WlShmPool,
    wl_buffer::WlBuffer,
    (wl_shm::Format, u32, u32, u32),
);

/// A still screen is sent again this often.
const KEEPALIVE: Duration = Duration::from_millis(200);
/// How long to wait before asking again for a screen that is switched off.
const REFUSED_WAIT: Duration = Duration::from_millis(200);
/// At most this many frames a second.
const MAX_FPS: u64 = 30;

/// An `appsrc` showing output `name`.
pub(crate) fn wlr_output_source(name: &str) -> Result<gst::Element, String> {
    let source = gst::ElementFactory::make("appsrc")
        .property("is-live", true)
        .property("do-timestamp", true)
        .property("format", gst::Format::Time)
        // Only the newest frame waits: a raw frame is 10 MB and more, and an
        // encoder slower than the screen would pile them up.
        .property("max-buffers", 1u64)
        .property("max-bytes", 0u64)
        .property_from_str("leaky-type", "downstream")
        .build()
        .map_err(|error| format!("DeskLink screen capture needs GStreamer appsrc: {error}"))?;
    let weak = source.downgrade();
    let name = name.to_string();
    std::thread::Builder::new()
        .name("desklink-wlr-capture".into())
        .spawn(move || {
            if let Err(error) = read(&name, &weak) {
                eprintln!("[DeskLink] Reading the extended display stopped: {error}");
                if let Some(source) = weak.upgrade() {
                    let _ = source.emit_by_name::<gst::FlowReturn>("end-of-stream", &[]);
                }
            }
        })
        .map_err(|error| error.to_string())?;
    Ok(source)
}

#[derive(Default)]
struct State {
    outputs: Vec<(wl_output::WlOutput, Option<String>)>,
    /// Registry names of outputs the desktop took away.
    removed: Vec<u32>,
    /// The frame's wanted shm buffer: format, width, height, stride.
    shm: Option<(wl_shm::Format, u32, u32, u32)>,
    buffer_done: bool,
    y_invert: bool,
    ready: bool,
    failed: bool,
}

fn read(name: &str, weak: &glib::WeakRef<gst::Element>) -> Result<(), String> {
    let conn = Connection::connect_to_env().map_err(|e| e.to_string())?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| e.to_string())?;
    let handle = queue.handle();
    let shm: wl_shm::WlShm = globals
        .bind(&handle, 1..=1, ())
        .map_err(|e| e.to_string())?;
    let copier: manager::ZwlrScreencopyManagerV1 = globals
        .bind(&handle, 2..=3, ())
        .map_err(|_| "This desktop cannot copy its screens (wlr-screencopy)".to_string())?;
    let mut state = State::default();
    let mut names = Vec::new();
    for global in globals.contents().clone_list() {
        if global.interface == "wl_output" && global.version >= 4 {
            let index = state.outputs.len();
            let output = globals.registry().bind::<wl_output::WlOutput, _, _>(
                global.name,
                4,
                &handle,
                index,
            );
            state.outputs.push((output, None));
            names.push(global.name);
        }
    }
    queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
    let (output, global) = state
        .outputs
        .iter()
        .zip(names)
        .find(|((_, n), _)| n.as_deref() == Some(name))
        .map(|((o, _), global)| (o.clone(), global))
        .ok_or_else(|| format!("The output {name} is gone"))?;
    let mut pool: Option<Pool> = None;
    let mut last: Option<(gst::Buffer, gst::Caps)> = None;
    let mut sent_at = Instant::now() - KEEPALIVE;
    let mut first = true;
    while let Some(source) = weak.upgrade() {
        drop(source);
        // The last copy was refused: the screen is switched off (idle) or
        // changing size. The last picture stands in until it is back, so the
        // share is not taken for a dead one.
        if state.failed {
            queue.roundtrip(&mut state).map_err(|e| e.to_string())?;
            if state.removed.contains(&global) {
                return Err(format!("The output {name} is gone"));
            }
            if let (Some((buffer, caps)), Some(source)) = (&last, weak.upgrade()) {
                push(&source, caps, buffer.clone())?;
                sent_at = Instant::now();
            }
            first = true;
            std::thread::sleep(REFUSED_WAIT);
        }
        state.shm = None;
        state.buffer_done = false;
        state.ready = false;
        state.failed = false;
        let copy = copier.capture_output(1, &output, &handle, ());
        while !(state.failed || state.buffer_done || (copier.version() < 3 && state.shm.is_some()))
        {
            queue
                .blocking_dispatch(&mut state)
                .map_err(|e| e.to_string())?;
        }
        if state.failed {
            copy.destroy();
            continue;
        }
        let wanted = state
            .shm
            .ok_or("The desktop offered no shared-memory frame")?;
        if pool.as_ref().is_none_or(|p| p.3 != wanted) {
            if let Some((_, old_pool, old_buffer, _)) = pool.take() {
                old_buffer.destroy();
                old_pool.destroy();
            }
            let (format, width, height, stride) = wanted;
            let size = (stride * height) as i32;
            let fd = unsafe { libc::memfd_create(c"desklink-capture".as_ptr(), libc::MFD_CLOEXEC) };
            if fd < 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let fd = unsafe { OwnedFd::from_raw_fd(fd) };
            std::fs::File::from(fd.try_clone().map_err(|e| e.to_string())?)
                .set_len(size as u64)
                .map_err(|e| e.to_string())?;
            let shm_pool = shm.create_pool(fd.as_fd(), size, &handle, ());
            let buffer = shm_pool.create_buffer(
                0,
                width as i32,
                height as i32,
                stride as i32,
                format,
                &handle,
                (),
            );
            pool = Some((fd, shm_pool, buffer, wanted));
        }
        let (fd, _, buffer, (format, width, height, stride)) = pool.as_ref().expect("made above");
        // The first frame at once; then only when something changed.
        if first {
            copy.copy(buffer);
        } else {
            copy.copy_with_damage(buffer);
        }
        first = false;
        conn.flush().map_err(|e| e.to_string())?;
        let started = Instant::now();
        // Waits for the copy, sending the last frame again while the screen
        // is still.
        while !(state.ready || state.failed) {
            let left = KEEPALIVE.saturating_sub(sent_at.elapsed());
            if dispatch_for(&conn, &mut queue, &mut state, left)? {
                continue;
            }
            if let (Some((buffer, caps)), Some(source)) = (&last, weak.upgrade()) {
                push(&source, caps, buffer.clone())?;
                sent_at = Instant::now();
            } else if weak.upgrade().is_none() {
                return Ok(());
            }
        }
        copy.destroy();
        if state.failed {
            // The output changed size or was switched off; try again.
            continue;
        }
        let Some(source) = weak.upgrade() else {
            return Ok(());
        };
        let (gst_format, depth) = match format {
            wl_shm::Format::Xrgb8888 => ("BGRx", 4),
            wl_shm::Format::Argb8888 => ("BGRA", 4),
            wl_shm::Format::Xbgr8888 => ("RGBx", 4),
            wl_shm::Format::Abgr8888 => ("RGBA", 4),
            other => return Err(format!("Unsupported screen format {other:?}")),
        };
        let row = (*width as usize) * depth;
        let map = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                (*stride * *height) as usize,
                libc::PROT_READ,
                libc::MAP_SHARED,
                fd.as_raw_fd(),
                0,
            )
        };
        if map == libc::MAP_FAILED {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let bytes =
            unsafe { std::slice::from_raw_parts(map as *const u8, (*stride * *height) as usize) };
        let mut data = Vec::with_capacity(row * *height as usize);
        for y in 0..*height as usize {
            let y = if state.y_invert {
                *height as usize - 1 - y
            } else {
                y
            };
            let start = y * *stride as usize;
            data.extend_from_slice(&bytes[start..start + row]);
        }
        unsafe { libc::munmap(map, (*stride * *height) as usize) };
        let caps = gst::Caps::builder("video/x-raw")
            .field("format", gst_format)
            .field("width", *width as i32)
            .field("height", *height as i32)
            .field("framerate", gst::Fraction::new(0, 1))
            .build();
        let frame = gst::Buffer::from_mut_slice(data);
        push(&source, &caps, frame.clone())?;
        sent_at = Instant::now();
        last = Some((frame, caps));
        // At most MAX_FPS.
        let spent = started.elapsed();
        let gap = Duration::from_millis(1000 / MAX_FPS);
        if spent < gap {
            std::thread::sleep(gap - spent);
        }
    }
    Ok(())
}

fn push(source: &gst::Element, caps: &gst::Caps, buffer: gst::Buffer) -> Result<(), String> {
    if source.property::<Option<gst::Caps>>("caps").as_ref() != Some(caps) {
        source.set_property("caps", caps);
    }
    match source.emit_by_name::<gst::FlowReturn>("push-buffer", &[&buffer]) {
        gst::FlowReturn::Ok => Ok(()),
        gst::FlowReturn::Flushing => Ok(()),
        other => Err(format!("The capture stopped ({other:?})")),
    }
}

/// Dispatches events for at most `wait`; false when nothing came.
fn dispatch_for(
    conn: &Connection,
    queue: &mut EventQueue<State>,
    state: &mut State,
    wait: Duration,
) -> Result<bool, String> {
    if queue.dispatch_pending(state).map_err(|e| e.to_string())? > 0 {
        return Ok(true);
    }
    conn.flush().map_err(|e| e.to_string())?;
    let Some(guard) = conn.prepare_read() else {
        return Ok(queue.dispatch_pending(state).map_err(|e| e.to_string())? > 0);
    };
    let mut poll = libc::pollfd {
        fd: guard.connection_fd().as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    let ready = unsafe { libc::poll(&mut poll, 1, wait.as_millis().min(i32::MAX as u128) as i32) };
    if ready <= 0 {
        return Ok(false);
    }
    guard.read().map_err(|e| e.to_string())?;
    Ok(queue.dispatch_pending(state).map_err(|e| e.to_string())? > 0)
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        state: &mut Self,
        _: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::GlobalRemove { name } = event {
            state.removed.push(name);
        }
    }
}

impl Dispatch<wl_output::WlOutput, usize> for State {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Name { name } = event {
            if let Some(entry) = state.outputs.get_mut(*index) {
                entry.1 = Some(name);
            }
        }
    }
}

impl Dispatch<frame::ZwlrScreencopyFrameV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &frame::ZwlrScreencopyFrameV1,
        event: frame::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            frame::Event::Buffer {
                format: WEnum::Value(format),
                width,
                height,
                stride,
            } => {
                // The first offer the encoder can take.
                if state.shm.is_none()
                    && matches!(
                        format,
                        wl_shm::Format::Xrgb8888
                            | wl_shm::Format::Argb8888
                            | wl_shm::Format::Xbgr8888
                            | wl_shm::Format::Abgr8888
                    )
                {
                    state.shm = Some((format, width, height, stride));
                }
            }
            frame::Event::BufferDone => state.buffer_done = true,
            frame::Event::Flags {
                flags: WEnum::Value(flags),
            } => {
                state.y_invert = flags.contains(frame::Flags::YInvert);
            }
            frame::Event::Ready { .. } => state.ready = true,
            frame::Event::Failed => state.failed = true,
            _ => {}
        }
    }
}

delegate_noop!(State: ignore wl_shm::WlShm);
delegate_noop!(State: wl_shm_pool::WlShmPool);
delegate_noop!(State: ignore wl_buffer::WlBuffer);
delegate_noop!(State: manager::ZwlrScreencopyManagerV1);
