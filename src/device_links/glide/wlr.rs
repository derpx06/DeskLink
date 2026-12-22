//! Glide on wlroots compositors (sway, Hyprland, river, labwc, niri), whose
//! portal has no InputCapture. As lan-mouse does: a one-pixel layer-shell
//! strip lies along the chosen edge, on top of everything; when the pointer
//! enters it the pointer is locked there (pointer-constraints), its motion
//! read as relative motion, the cursor hidden, and the keyboard taken
//! (exclusive keyboard focus, compositor shortcuts inhibited). Release undoes
//! that; the strip crosses again only after the pointer has left it, so a
//! pointer handed back onto the edge does not bounce straight back.
//!
//! One connection: a reader thread dispatches its events; the worker sends
//! requests on it (wayland-client's connection and proxies are `Sync`).

use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_keyboard, wl_output, wl_pointer, wl_registry,
    wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{delegate_noop, Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::wp::keyboard_shortcuts_inhibit::zv1::client::{
    zwp_keyboard_shortcuts_inhibit_manager_v1 as inhibit_manager,
    zwp_keyboard_shortcuts_inhibitor_v1 as inhibitor,
};
use wayland_protocols::wp::pointer_constraints::zv1::client::{
    zwp_locked_pointer_v1 as locked_pointer, zwp_pointer_constraints_v1 as constraints,
};
use wayland_protocols::wp::relative_pointer::zv1::client::{
    zwp_relative_pointer_manager_v1 as relative_manager, zwp_relative_pointer_v1 as relative,
};
use wayland_protocols::xdg::xdg_output::zv1::client::{zxdg_output_manager_v1, zxdg_output_v1};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1 as layer_shell, zwlr_layer_surface_v1 as layer_surface,
};

use super::*;

const NEEDED: [&str; 5] = [
    "zwlr_layer_shell_v1",
    "zwp_pointer_constraints_v1",
    "zwp_relative_pointer_manager_v1",
    "wl_shm",
    "wl_compositor",
];

/// Whether the compositor offers what this needs (asked only on Wayland,
/// where the portal has no InputCapture).
pub(super) fn supported() -> bool {
    let Ok(conn) = Connection::connect_to_env() else {
        return false;
    };
    let Ok((globals, _queue)) = registry_queue_init::<Probe>(&conn) else {
        return false;
    };
    let names: Vec<String> = globals
        .contents()
        .clone_list()
        .into_iter()
        .map(|global| global.interface)
        .collect();
    NEEDED
        .iter()
        .all(|needed| names.iter().any(|name| name == needed))
}

struct Probe;
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Probe {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

struct Output {
    output: wl_output::WlOutput,
    position: (i32, i32),
    size: (i32, i32),
}

/// The strip on the armed edge.
struct Strip {
    surface: wl_surface::WlSurface,
    layer: layer_surface::ZwlrLayerSurfaceV1,
    barrier: Barrier,
    origin: (i32, i32),
    /// The transparent picture it shows; kept while it is attached.
    buffer: Option<wl_buffer::WlBuffer>,
}

#[derive(Default)]
struct Inner {
    outputs: Vec<Output>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    strip: Option<Strip>,
    active: Option<u32>,
    next_id: u32,
    locked: Option<locked_pointer::ZwpLockedPointerV1>,
    relative: Option<relative::ZwpRelativePointerV1>,
    inhibitor: Option<inhibitor::ZwpKeyboardShortcutsInhibitorV1>,
    /// Released onto the strip: it crosses again only after a leave.
    wait_leave: bool,
    /// The strip has the pointer now.
    on_strip: bool,
    /// A crossing whose lock was asked for and not granted yet.
    pending: Option<(u32, (f64, f64))>,
    /// Crossings in a row the pointer left again with no lock granted.
    unlocked: u32,
}

/// So many mean the desktop grants a strip no lock at all (labwc locks for windows only); one is a quick hand.
const UNLOCKED_LIMIT: u32 = 3;

struct Shared {
    conn: Connection,
    handle: QueueHandle<Handler>,
    compositor: wl_compositor::WlCompositor,
    shm: wl_shm::WlShm,
    layers: layer_shell::ZwlrLayerShellV1,
    constraints: constraints::ZwpPointerConstraintsV1,
    relatives: relative_manager::ZwpRelativePointerManagerV1,
    inhibits: Option<inhibit_manager::ZwpKeyboardShortcutsInhibitManagerV1>,
    seat: wl_seat::WlSeat,
    /// Where each screen is on the desktop, also for one plugged in later.
    xdg: Option<zxdg_output_manager_v1::ZxdgOutputManagerV1>,
    inner: Mutex<Inner>,
    signals: Arc<Mutex<VecDeque<Signal>>>,
    generation: u64,
    stop: AtomicBool,
}

#[derive(Clone)]
struct Handler(Arc<Shared>);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The wlroots capture; dropping it lets go and ends the reader.
pub(super) struct WlrCapture(Arc<Shared>);

impl WlrCapture {
    pub(super) fn open(
        generation: u64,
        signals: Arc<Mutex<VecDeque<Signal>>>,
    ) -> Result<Self, String> {
        let failed =
            |error: &dyn std::fmt::Display| format!("Glide could not use this desktop: {error}");
        let conn = Connection::connect_to_env().map_err(|e| failed(&e))?;
        let (globals, mut queue) = registry_queue_init::<Handler>(&conn).map_err(|e| failed(&e))?;
        let handle = queue.handle();
        let bind_error = |e: wayland_client::globals::BindError| failed(&e);
        let compositor = globals.bind(&handle, 4..=6, ()).map_err(bind_error)?;
        let shm = globals.bind(&handle, 1..=1, ()).map_err(bind_error)?;
        let layers = globals.bind(&handle, 1..=4, ()).map_err(bind_error)?;
        let constraints = globals.bind(&handle, 1..=1, ()).map_err(bind_error)?;
        let relatives = globals.bind(&handle, 1..=1, ()).map_err(bind_error)?;
        let inhibits = globals.bind(&handle, 1..=1, ()).ok();
        let seat = globals.bind(&handle, 5..=7, ()).map_err(bind_error)?;
        let xdg: Option<zxdg_output_manager_v1::ZxdgOutputManagerV1> =
            globals.bind(&handle, 2..=3, ()).ok();
        let shared = Arc::new(Shared {
            conn: conn.clone(),
            handle: handle.clone(),
            compositor,
            shm,
            layers,
            constraints,
            relatives,
            inhibits,
            seat,
            xdg,
            inner: Mutex::new(Inner::default()),
            signals,
            generation,
            stop: AtomicBool::new(false),
        });
        let mut state = Handler(Arc::clone(&shared));
        for global in globals.contents().clone_list() {
            if global.interface == "wl_output" {
                state.add_output(&globals.registry().clone(), global.name, global.version);
            }
        }
        queue.roundtrip(&mut state).map_err(|e| failed(&e))?;
        queue.roundtrip(&mut state).map_err(|e| failed(&e))?;
        std::thread::Builder::new()
            .name("desklink-wlr-glide".into())
            .spawn(move || {
                while !state.0.stop.load(Ordering::Acquire) {
                    if queue.blocking_dispatch(&mut state).is_err() {
                        send_closed(state.0.generation);
                        return;
                    }
                }
            })
            .map_err(|e| failed(&e))?;
        Ok(Self(shared))
    }

    /// The screens now, and a strip on `edge` of them.
    pub(super) fn arm(&self, edge: Edge) -> Result<Barrier, ArmError> {
        let shared = &self.0;
        let mut inner = lock(&shared.inner);
        inner.drop_strip();
        if inner.unlocked >= UNLOCKED_LIMIT {
            return Err(ArmError::Retry(
                "this desktop does not let DeskLink hold the mouse".into(),
            ));
        }
        let zones: Vec<Zone> = inner
            .outputs
            .iter()
            .filter(|o| o.size.0 > 0 && o.size.1 > 0)
            .map(|o| Zone {
                x: o.position.0,
                y: o.position.1,
                width: o.size.0,
                height: o.size.1,
            })
            .collect();
        let barrier = Barrier::on(edge, &zones).ok_or_else(|| {
            ArmError::Retry("This desktop has not said where its screens are".into())
        })?;
        let output = inner
            .outputs
            .iter()
            .find(|o| {
                Barrier::on(
                    edge,
                    &[Zone {
                        x: o.position.0,
                        y: o.position.1,
                        width: o.size.0,
                        height: o.size.1,
                    }],
                ) == Some(barrier)
            })
            .ok_or_else(|| ArmError::Retry("The edge's screen is gone".into()))?;
        let origin = output.position;
        let surface = shared.compositor.create_surface(&shared.handle, ());
        let layer = shared.layers.get_layer_surface(
            &surface,
            Some(&output.output),
            layer_shell::Layer::Overlay,
            "desklink-glide".into(),
            &shared.handle,
            (),
        );
        use layer_surface::Anchor;
        let (anchor, size) = match edge {
            Edge::Left => (Anchor::Left | Anchor::Top | Anchor::Bottom, (1, 0)),
            Edge::Right => (Anchor::Right | Anchor::Top | Anchor::Bottom, (1, 0)),
            Edge::Top => (Anchor::Top | Anchor::Left | Anchor::Right, (0, 1)),
            Edge::Bottom => (Anchor::Bottom | Anchor::Left | Anchor::Right, (0, 1)),
        };
        layer.set_anchor(anchor);
        layer.set_size(size.0, size.1);
        // On the real edge, over any bar.
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(layer_surface::KeyboardInteractivity::None);
        surface.commit();
        inner.strip = Some(Strip {
            surface,
            layer,
            barrier,
            origin,
            buffer: None,
        });
        inner.wait_leave = false;
        drop(inner);
        shared
            .conn
            .flush()
            .map_err(|e| ArmError::Retry(format!("The desktop stopped answering: {e}")))?;
        Ok(barrier)
    }

    pub(super) fn disable(&self) {
        let mut inner = lock(&self.0.inner);
        inner.let_go();
        inner.drop_strip();
        drop(inner);
        let _ = self.0.conn.flush();
    }

    pub(super) fn release(&self, _activation: u32, x: f64, y: f64) -> bool {
        let mut inner = lock(&self.0.inner);
        if let (Some(locked), Some(strip)) = (&inner.locked, &inner.strip) {
            // Honoured only inside the strip; the edge is where it stays.
            locked.set_cursor_position_hint(
                x - f64::from(strip.origin.0),
                y - f64::from(strip.origin.1),
            );
        }
        inner.let_go();
        drop(inner);
        self.0.conn.flush().is_ok()
    }
}

impl Drop for WlrCapture {
    fn drop(&mut self) {
        self.disable();
        self.0.stop.store(true, Ordering::Release);
        // An answer wakes the reader so it sees `stop`.
        self.0.conn.display().sync(&self.0.handle, ());
        let _ = self.0.conn.flush();
    }
}

impl Inner {
    fn let_go(&mut self) {
        self.pending = None;
        let was = self.active.take().is_some();
        if let Some(locked) = self.locked.take() {
            locked.destroy();
        }
        if let Some(relative) = self.relative.take() {
            relative.destroy();
        }
        if let Some(inhibitor) = self.inhibitor.take() {
            inhibitor.destroy();
        }
        if let Some(strip) = &self.strip {
            strip
                .layer
                .set_keyboard_interactivity(layer_surface::KeyboardInteractivity::None);
            strip.surface.commit();
        }
        if was && self.on_strip {
            self.wait_leave = true;
        }
    }

    fn drop_strip(&mut self) {
        if self.pending.is_some() {
            self.let_go();
        }
        if let Some(strip) = self.strip.take() {
            strip.layer.destroy();
            strip.surface.destroy();
            if let Some(buffer) = strip.buffer {
                buffer.destroy();
            }
        }
        self.on_strip = false;
    }
}

impl Handler {
    fn forward(&self, captured: Captured) {
        send_command(Command::Captured(self.0.generation, captured));
    }

    fn signal(&self, signal: Signal) {
        lock(&self.0.signals).push_back(signal);
        // Wakes the worker now rather than after its armed nap.
        self.forward(Captured::Start(0));
    }

    fn add_output(&mut self, registry: &wl_registry::WlRegistry, name: u32, version: u32) {
        let output: wl_output::WlOutput = registry.bind(name, version.min(4), &self.0.handle, name);
        if let Some(xdg) = &self.0.xdg {
            xdg.get_xdg_output(&output, &self.0.handle, name);
        }
        lock(&self.0.inner).outputs.push(Output {
            output,
            position: (0, 0),
            size: (0, 0),
        });
    }

    fn entered(&self, surface: &wl_surface::WlSurface, serial: u32, at: (f64, f64)) {
        let shared = &self.0;
        let mut inner = lock(&shared.inner);
        let Some(strip) = &inner.strip else {
            return;
        };
        if &strip.surface != surface {
            return;
        }
        inner.on_strip = true;
        if inner.wait_leave || inner.active.is_some() || inner.pending.is_some() {
            return;
        }
        let Some(pointer) = inner.pointer.clone() else {
            return;
        };
        let strip = inner.strip.as_ref().expect("checked above");
        let barrier = strip.barrier;
        let (x, y) = (
            f64::from(strip.origin.0) + at.0,
            f64::from(strip.origin.1) + at.1,
        );
        let cursor = if barrier.edge.vertical() {
            (f64::from(barrier.x1), y)
        } else {
            (x, f64::from(barrier.y1))
        };
        let surface = strip.surface.clone();
        strip
            .layer
            .set_keyboard_interactivity(layer_surface::KeyboardInteractivity::Exclusive);
        surface.commit();
        // The cursor is hidden while it is over the strip.
        pointer.set_cursor(serial, None, 0, 0);
        inner.locked = Some(shared.constraints.lock_pointer(
            &surface,
            &pointer,
            None,
            constraints::Lifetime::Persistent,
            &shared.handle,
            (),
        ));
        inner.relative = Some(
            shared
                .relatives
                .get_relative_pointer(&pointer, &shared.handle, ()),
        );
        inner.inhibitor = shared
            .inhibits
            .as_ref()
            .map(|manager| manager.inhibit_shortcuts(&surface, &shared.seat, &shared.handle, ()));
        inner.next_id = inner.next_id.wrapping_add(1).max(1);
        let id = inner.next_id;
        // Not captured until the desktop says the pointer is held.
        inner.pending = Some((id, cursor));
        drop(inner);
        let _ = shared.conn.flush();
    }

    fn active(&self) -> bool {
        lock(&self.0.inner).active.is_some()
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Handler {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == "wl_output" => {
                state.add_output(registry, name, version);
                state.signal(Signal::ZonesChanged);
            }
            wl_registry::Event::GlobalRemove { name } => {
                let mut inner = lock(&state.0.inner);
                let before = inner.outputs.len();
                inner
                    .outputs
                    .retain(|o| o.output.data::<u32>() != Some(&name));
                let changed = inner.outputs.len() != before;
                drop(inner);
                if changed {
                    state.signal(Signal::ZonesChanged);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_output::WlOutput, u32> for Handler {
    fn event(
        state: &mut Self,
        output: &wl_output::WlOutput,
        event: wl_output::Event,
        _: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // Until xdg-output says better (or without it): the mode, at the
        // geometry's place.
        let mut inner = lock(&state.0.inner);
        let Some(entry) = inner.outputs.iter_mut().find(|o| &o.output == output) else {
            return;
        };
        match event {
            wl_output::Event::Geometry { x, y, .. } if entry.size == (0, 0) => {
                entry.position = (x, y)
            }
            wl_output::Event::Mode {
                flags: WEnum::Value(flags),
                width,
                height,
                ..
            } if flags.contains(wl_output::Mode::Current) && entry.size == (0, 0) => {
                entry.size = (width, height);
            }
            _ => {}
        }
    }
}

impl Dispatch<zxdg_output_v1::ZxdgOutputV1, u32> for Handler {
    fn event(
        state: &mut Self,
        _: &zxdg_output_v1::ZxdgOutputV1,
        event: zxdg_output_v1::Event,
        name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut inner = lock(&state.0.inner);
        let armed = inner.strip.is_some();
        let Some(entry) = inner
            .outputs
            .iter_mut()
            .find(|o| o.output.data::<u32>() == Some(name))
        else {
            return;
        };
        let before = (entry.position, entry.size);
        match event {
            zxdg_output_v1::Event::LogicalPosition { x, y } => entry.position = (x, y),
            zxdg_output_v1::Event::LogicalSize { width, height } => entry.size = (width, height),
            _ => return,
        }
        let changed = before != (entry.position, entry.size);
        drop(inner);
        if changed && armed {
            state.signal(Signal::ZonesChanged);
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for Handler {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(caps),
        } = event
        else {
            return;
        };
        let mut inner = lock(&state.0.inner);
        if caps.contains(wl_seat::Capability::Pointer) && inner.pointer.is_none() {
            inner.pointer = Some(seat.get_pointer(handle, ()));
        }
        if caps.contains(wl_seat::Capability::Keyboard) && inner.keyboard.is_none() {
            inner.keyboard = Some(seat.get_keyboard(handle, ()));
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for Handler {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface,
                surface_x,
                surface_y,
            } => {
                state.entered(&surface, serial, (surface_x, surface_y));
            }
            wl_pointer::Event::Leave { surface, .. } => {
                let mut inner = lock(&state.0.inner);
                if inner
                    .strip
                    .as_ref()
                    .is_some_and(|strip| strip.surface == surface)
                {
                    inner.on_strip = false;
                    inner.wait_leave = false;
                    if inner.pending.is_some() {
                        inner.let_go();
                        inner.unlocked += 1;
                        let never = inner.unlocked >= UNLOCKED_LIMIT;
                        drop(inner);
                        let _ = state.0.conn.flush();
                        if never {
                            // Arming again says why.
                            state.signal(Signal::ZonesChanged);
                        }
                    }
                }
            }
            wl_pointer::Event::Button {
                button,
                state: WEnum::Value(pressed),
                ..
            } if state.active() => {
                state.forward(Captured::Button(
                    button,
                    pressed == wl_pointer::ButtonState::Pressed,
                ));
            }
            wl_pointer::Event::Axis {
                axis: WEnum::Value(axis),
                value,
                ..
            } if state.active() => {
                state.forward(match axis {
                    wl_pointer::Axis::HorizontalScroll => Captured::Scroll(value, 0.0),
                    _ => Captured::Scroll(0.0, value),
                });
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for Handler {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Key {
                key,
                state: WEnum::Value(key_state),
                ..
            } if state.active() => {
                match key_state {
                    wl_keyboard::KeyState::Pressed => state.forward(Captured::Key(key, true)),
                    wl_keyboard::KeyState::Released => state.forward(Captured::Key(key, false)),
                    // The phone repeats on its own.
                    _ => {}
                }
            }
            wl_keyboard::Event::Modifiers { mods_locked, .. } if state.active() => {
                state.forward(Captured::Locked(mods_locked));
            }
            // The keymap's file is closed as it drops.
            _ => {}
        }
    }
}

impl Dispatch<relative::ZwpRelativePointerV1, ()> for Handler {
    fn event(
        state: &mut Self,
        _: &relative::ZwpRelativePointerV1,
        event: relative::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let relative::Event::RelativeMotion { dx, dy, .. } = event {
            if state.active() && (dx, dy) != (0.0, 0.0) {
                state.forward(Captured::Motion(dx, dy));
            }
        }
    }
}

impl Dispatch<locked_pointer::ZwpLockedPointerV1, ()> for Handler {
    fn event(
        state: &mut Self,
        locked: &locked_pointer::ZwpLockedPointerV1,
        event: locked_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, locked_pointer::Event::Locked) {
            let mut inner = lock(&state.0.inner);
            if inner.locked.as_ref() == Some(locked) {
                if let Some((id, cursor)) = inner.pending.take() {
                    inner.unlocked = 0;
                    inner.active = Some(id);
                    drop(inner);
                    state.signal(Signal::Activated { id, cursor });
                }
            }
            return;
        }
        // The compositor ended the lock itself (a lock screen, a workspace
        // switch): the capture is over, as the portal's Deactivated says.
        if matches!(event, locked_pointer::Event::Unlocked) {
            let mut inner = lock(&state.0.inner);
            if inner.locked.as_ref() == Some(locked) {
                inner.let_go();
                drop(inner);
                let _ = state.0.conn.flush();
                state.signal(Signal::Deactivated);
            }
        }
    }
}

impl Dispatch<layer_surface::ZwlrLayerSurfaceV1, ()> for Handler {
    fn event(
        state: &mut Self,
        layer: &layer_surface::ZwlrLayerSurfaceV1,
        event: layer_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            layer_surface::Event::Configure {
                serial,
                width,
                height,
            } => {
                layer.ack_configure(serial);
                let mut inner = lock(&state.0.inner);
                let Some(strip) = inner.strip.as_mut().filter(|s| &s.layer == layer) else {
                    return;
                };
                if let Some(buffer) = state.transparent(width.max(1) as i32, height.max(1) as i32) {
                    strip.surface.attach(Some(&buffer), 0, 0);
                    if let Some(old) = strip.buffer.replace(buffer) {
                        old.destroy();
                    }
                }
                strip.surface.commit();
                drop(inner);
                let _ = state.0.conn.flush();
            }
            layer_surface::Event::Closed => state.signal(Signal::ZonesChanged),
            _ => {}
        }
    }
}

impl Handler {
    /// A fully transparent buffer of `width` x `height`.
    fn transparent(&self, width: i32, height: i32) -> Option<wl_buffer::WlBuffer> {
        let size = width.checked_mul(height)?.checked_mul(4)?;
        let fd = unsafe { libc::memfd_create(c"desklink-glide".as_ptr(), libc::MFD_CLOEXEC) };
        if fd < 0 {
            return None;
        }
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        std::fs::File::from(fd.try_clone().ok()?)
            .set_len(size as u64)
            .ok()?;
        let pool = self.0.shm.create_pool(fd.as_fd(), size, &self.0.handle, ());
        let buffer = pool.create_buffer(
            0,
            width,
            height,
            width * 4,
            wl_shm::Format::Argb8888,
            &self.0.handle,
            (),
        );
        pool.destroy();
        Some(buffer)
    }
}

delegate_noop!(Handler: wl_compositor::WlCompositor);
delegate_noop!(Handler: ignore wl_shm::WlShm);
delegate_noop!(Handler: wl_shm_pool::WlShmPool);
delegate_noop!(Handler: ignore wl_buffer::WlBuffer);
delegate_noop!(Handler: ignore wl_surface::WlSurface);
delegate_noop!(Handler: ignore wl_callback::WlCallback);
delegate_noop!(Handler: layer_shell::ZwlrLayerShellV1);
delegate_noop!(Handler: constraints::ZwpPointerConstraintsV1);
delegate_noop!(Handler: relative_manager::ZwpRelativePointerManagerV1);
delegate_noop!(Handler: inhibit_manager::ZwpKeyboardShortcutsInhibitManagerV1);
delegate_noop!(Handler: ignore inhibitor::ZwpKeyboardShortcutsInhibitorV1);
delegate_noop!(Handler: zxdg_output_manager_v1::ZxdgOutputManagerV1);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_links::webrtc::remote_desktop_portal::{
        DesktopSession, PortalInputAction as Action, PortalStream,
    };
    use crate::device_links::webrtc::wlr_input::WlrInput;

    /// Drives a real wlroots compositor (`WAYLAND_DISPLAY` an absolute path
    /// to a headless sway of 1280x720): the virtual pointer pushes into the
    /// right edge, and what Glide captures is read from its queue.
    #[test]
    #[ignore = "needs a running wlroots compositor"]
    fn live_strip_crossing_capture_and_release() {
        use std::time::Duration;
        struct Desk(WlrInput, PortalStream);
        impl DesktopSession for Desk {
            fn active(&self) -> PortalStream {
                self.1
            }
            fn stream_count(&self) -> usize {
                1
            }
            fn next_stream(&self) -> PortalStream {
                self.1
            }
            fn knows_active_pixels(&self) -> bool {
                true
            }
            fn set_active_pixels(&self, _: (i32, i32)) {}
            fn is_session_closed(&self) -> bool {
                false
            }
            fn pointer_motion(&self, dx: f64, dy: f64) -> Result<(), String> {
                self.0.motion(dx, dy)
            }
            fn pointer_motion_absolute(&self, x: f64, y: f64) -> Result<(), String> {
                self.0.motion_absolute(&self.1, None, x, y)
            }
            fn pointer_button(&self, button: i32, pressed: bool) -> Result<(), String> {
                self.0.button(button, pressed)
            }
            fn pointer_axis(&self, _: f64, _: f64, _: bool) -> Result<(), String> {
                Ok(())
            }
            fn keyboard_keysym(&self, keysym: i32, pressed: bool) -> Result<(), String> {
                self.0.key(keysym, pressed)
            }
        }
        assert!(supported());
        let pause = || std::thread::sleep(Duration::from_millis(200));
        let (sender, commands) = mpsc::sync_channel(256);
        assert!(queue().set(sender).is_ok());
        let desk = Desk(
            WlrInput::connect().unwrap(),
            PortalStream {
                node_id: 1,
                width: 1280,
                height: 720,
                pipewire_serial: None,
            },
        );
        desk.apply(Action::AbsoluteMotion(640.0, 300.0)).unwrap();
        pause();
        let signals: Arc<Mutex<VecDeque<Signal>>> = Default::default();
        let capture = WlrCapture::open(5, Arc::clone(&signals)).unwrap();
        capture.arm(Edge::Right).unwrap();
        pause();
        assert!(lock(&signals).is_empty());
        desk.apply(Action::AbsoluteMotion(1279.0, 300.0)).unwrap();
        pause();
        let activated = lock(&signals).pop_front();
        if activated.is_none() {
            // labwc: nothing is captured, not even the keyboard, and arming says why.
            for _ in 0..UNLOCKED_LIMIT {
                desk.apply(Action::AbsoluteMotion(640.0, 300.0)).unwrap();
                pause();
                desk.apply(Action::AbsoluteMotion(1279.0, 300.0)).unwrap();
                pause();
            }
            assert_eq!(lock(&signals).pop_front(), Some(Signal::ZonesChanged));
            assert!(capture.arm(Edge::Right).is_err());
            assert!(!commands.try_iter().any(
                |c| matches!(c, Command::Captured(5, captured) if captured != Captured::Start(0))
            ));
            return;
        }
        let Some(Signal::Activated { id, cursor }) = activated else {
            panic!("no crossing: {activated:?}");
        };
        assert_eq!(cursor, (1280.0, 300.0));
        while commands.try_recv().is_ok() {}
        desk.apply(Action::RelativeMotion(-20.0, 10.0)).unwrap();
        desk.apply(Action::Button {
            evdev_code: 0x110,
            pressed: true,
        })
        .unwrap();
        desk.apply(Action::Button {
            evdev_code: 0x110,
            pressed: false,
        })
        .unwrap();
        desk.apply(Action::Key {
            keysym: 0x61,
            pressed: true,
        })
        .unwrap();
        desk.apply(Action::Key {
            keysym: 0x61,
            pressed: false,
        })
        .unwrap();
        pause();
        let got: Vec<Captured> = commands
            .try_iter()
            .filter_map(|c| match c {
                Command::Captured(5, captured) => Some(captured),
                _ => None,
            })
            .collect();
        assert!(
            got.iter()
                .any(|c| matches!(c, Captured::Motion(dx, dy) if *dx < 0.0 && *dy > 0.0)),
            "{got:?}"
        );
        assert!(got.contains(&Captured::Button(0x110, true)), "{got:?}");
        assert!(got.contains(&Captured::Button(0x110, false)), "{got:?}");
        assert!(
            got.iter().any(|c| matches!(c, Captured::Key(_, true))),
            "{got:?}"
        );
        assert!(
            got.iter().any(|c| matches!(c, Captured::Key(_, false))),
            "{got:?}"
        );
        assert!(capture.release(id, 1277.0, 300.0));
        pause();
        // Still on the strip: no crossing back until the pointer has left.
        desk.apply(Action::RelativeMotion(5.0, 0.0)).unwrap();
        pause();
        assert!(lock(&signals).is_empty(), "bounced: {:?}", lock(&signals));
        while commands.try_recv().is_ok() {}
        desk.apply(Action::RelativeMotion(-50.0, 0.0)).unwrap();
        pause();
        assert!(commands
            .try_iter()
            .all(|c| !matches!(c, Command::Captured(5, Captured::Motion(..)))));
        desk.apply(Action::AbsoluteMotion(1279.0, 400.0)).unwrap();
        pause();
        assert!(
            matches!(lock(&signals).pop_front(), Some(Signal::Activated { .. })),
            "crosses again after leaving"
        );
        drop(capture);
    }
}
