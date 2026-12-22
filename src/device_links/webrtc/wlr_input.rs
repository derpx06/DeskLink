//! Phone control on wlroots compositors (sway, Hyprland, labwc, river, niri).
//! Their portal (xdg-desktop-portal-wlr, -hyprland) shares the screen but has
//! no RemoteDesktop, so the picture still comes from the portal and the input
//! goes through the compositor's virtual pointer (`zwlr_virtual_pointer_v1`)
//! and virtual keyboard (`zwp_virtual_keyboard_v1`) instead.
//!
//! These protocols ask nobody, so, as on X11 (`x11_desktop`), only a phone
//! approved at this desk (Remote Control → Approve…) may use them.
//!
//! The keyboard carries its own keymap: one key per keysym, added as needed
//! and uploaded again (as `wtype` does), so any character can be typed
//! whatever the desk's layout.

use std::cell::{Cell, RefCell};
use std::io::Write;
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_output, wl_pointer, wl_registry, wl_seat};
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols::xdg::xdg_output::zv1::client::{zxdg_output_manager_v1, zxdg_output_v1};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1, zwp_virtual_keyboard_v1,
};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1, zwlr_virtual_pointer_v1,
};

use super::remote_desktop_portal::{DesktopSession, PortalStream, RemoteDesktopPortal};

/// Whether this session should control the screen through this module: a
/// Wayland session whose portal shares the screen but cannot control it, on
/// a compositor that offers both virtual input protocols.
pub(crate) fn wanted() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty())
        && !super::remote_desktop_portal::remote_desktop_offered()
        && offered()
}

/// Whether the compositor offers a virtual pointer and a virtual keyboard.
pub(crate) fn offered() -> bool {
    let Ok(connection) = Connection::connect_to_env() else {
        return false;
    };
    let Ok((globals, _queue)) = registry_queue_init::<Outputs>(&connection) else {
        return false;
    };
    let names: Vec<String> = globals
        .contents()
        .clone_list()
        .into_iter()
        .map(|global| global.interface)
        .collect();
    has_both(&names)
}

fn has_both(interfaces: &[String]) -> bool {
    let has = |name: &str| interfaces.iter().any(|interface| interface == name);
    has("zwlr_virtual_pointer_manager_v1") && has("zwp_virtual_keyboard_manager_v1")
}

#[derive(Default)]
struct Output {
    output: Option<wl_output::WlOutput>,
    position: Option<(i32, i32)>,
    logical: Option<(i32, i32)>,
    pixels: Option<(i32, i32)>,
}

#[derive(Default)]
struct Outputs(Vec<Output>);

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Outputs {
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

impl Dispatch<wl_output::WlOutput, usize> for Outputs {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let (
            wl_output::Event::Mode {
                flags: wayland_client::WEnum::Value(flags),
                width,
                height,
                ..
            },
            Some(output),
        ) = (event, state.0.get_mut(*index))
        {
            if flags.contains(wl_output::Mode::Current) {
                output.pixels = Some((width, height));
            }
        }
    }
}

impl Dispatch<zxdg_output_v1::ZxdgOutputV1, usize> for Outputs {
    fn event(
        state: &mut Self,
        _: &zxdg_output_v1::ZxdgOutputV1,
        event: zxdg_output_v1::Event,
        index: &usize,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(output) = state.0.get_mut(*index) else {
            return;
        };
        match event {
            zxdg_output_v1::Event::LogicalPosition { x, y } => output.position = Some((x, y)),
            zxdg_output_v1::Event::LogicalSize { width, height } => {
                output.logical = Some((width, height));
            }
            _ => {}
        }
    }
}

delegate_noop!(Outputs: ignore wl_seat::WlSeat);
delegate_noop!(Outputs: zxdg_output_manager_v1::ZxdgOutputManagerV1);
delegate_noop!(Outputs: zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1);
delegate_noop!(Outputs: zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1);
delegate_noop!(Outputs: zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1);
delegate_noop!(Outputs: zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1);

/// The output a shared screen is: the one of its size (logical or pixels) at
/// the portal's position, else the only one of its size, else the one at the
/// position, else the only output. Size first: Hyprland's portal says (0, 0)
/// for every screen.
fn output_for(
    outputs: &[Output],
    stream: (i32, i32),
    position: Option<(i32, i32)>,
) -> Option<usize> {
    let placed = |i: &usize| position.is_some() && outputs[*i].position == position;
    let sized: Vec<usize> = (0..outputs.len())
        .filter(|&i| outputs[i].logical == Some(stream) || outputs[i].pixels == Some(stream))
        .collect();
    sized
        .iter()
        .copied()
        .find(placed)
        .or_else(|| sized.first().copied())
        .or_else(|| (0..outputs.len()).find(placed))
        .or((outputs.len() == 1).then_some(0))
}

/// XKB modifier bits, as the keymap's `complete` types define them.
const SHIFT: u32 = 1;
const LOCK: u32 = 2;
const CONTROL: u32 = 4;
const MOD1: u32 = 8;
const MOD4: u32 = 64;
const MOD5: u32 = 128;

/// The modifier a keysym sets: (bit, name in the keymap).
fn modifier(keysym: u32) -> Option<(u32, &'static str)> {
    Some(match keysym {
        0xffe1 | 0xffe2 => (SHIFT, "Shift"),
        0xffe5 => (LOCK, "Lock"),
        0xffe3 | 0xffe4 => (CONTROL, "Control"),
        0xffe7..=0xffea => (MOD1, "Mod1"),
        0xffeb | 0xffec => (MOD4, "Mod4"),
        0xfe03 => (MOD5, "Mod5"),
        _ => return None,
    })
}

/// Keysyms every keymap starts with, so ordinary typing never re-uploads it.
fn seed() -> Vec<u32> {
    let mut keys: Vec<u32> = (0x20..=0x7e).collect();
    keys.extend([
        0xff08, 0xff09, 0xff0d, 0xff1b, 0xffff, 0xff50, 0xff51, 0xff52, 0xff53, 0xff54, 0xff55,
        0xff56, 0xff57, 0xff63, 0xff67, // editing and arrows
        0xffe1, 0xffe2, 0xffe3, 0xffe4, 0xffe5, 0xffe7, 0xffe9, 0xffea, 0xffeb, 0xffec,
        0xfe03, // modifiers
        0x1008ff11, 0x1008ff12, 0x1008ff13, 0x1008ff14, 0x1008ff16, 0x1008ff17, 0x1008ff02,
        0x1008ff03, // volume, media, brightness
    ]);
    keys.extend(0xffbe..=0xffc9); // F1-F12
    keys
}

/// XKB keycodes 9..=255: one key per keysym.
const FIRST_KEYCODE: u32 = 9;
const MAX_KEYS: usize = 255 - FIRST_KEYCODE as usize + 1;

/// One key per keysym; `index + 9` is its XKB keycode, `index + 1` the
/// Wayland key.
struct Keymap(Vec<u32>);

impl Keymap {
    fn new() -> Self {
        Self(seed())
    }

    /// The Wayland key for `keysym`, and whether the keymap had to change.
    fn key(&mut self, keysym: u32) -> (u32, bool) {
        if let Some(index) = self.0.iter().position(|&known| known == keysym) {
            return (index as u32 + 1, false);
        }
        if self.0.len() >= MAX_KEYS {
            self.0 = seed();
        }
        self.0.push(keysym);
        (self.0.len() as u32, true)
    }

    fn known(&self, keysym: u32) -> Option<u32> {
        self.0
            .iter()
            .position(|&known| known == keysym)
            .map(|index| index as u32 + 1)
    }

    fn text(&self) -> String {
        let mut keycodes = String::new();
        let mut symbols = String::new();
        for (index, keysym) in self.0.iter().enumerate() {
            let code = index as u32 + FIRST_KEYCODE;
            keycodes.push_str(&format!("<K{code}> = {code};\n"));
            symbols.push_str(&format!("key <K{code}> {{ [ 0x{keysym:x} ] }};\n"));
            if let Some((_, name)) = modifier(*keysym) {
                symbols.push_str(&format!("modifier_map {name} {{ <K{code}> }};\n"));
            }
        }
        format!(
            "xkb_keymap {{\n\
             xkb_keycodes \"desklink\" {{ minimum = 8; maximum = 255;\n{keycodes}}};\n\
             xkb_types \"desklink\" {{ include \"complete\" }};\n\
             xkb_compatibility \"desklink\" {{ include \"complete\" }};\n\
             xkb_symbols \"desklink\" {{\n{symbols}}};\n\
             }};\n"
        )
    }
}

/// The compositor's virtual pointer and keyboard.
pub(crate) struct WlrInput {
    connection: Connection,
    queue: RefCell<EventQueue<Outputs>>,
    state: RefCell<Outputs>,
    handle: QueueHandle<Outputs>,
    seat: Option<wl_seat::WlSeat>,
    pointers: zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
    /// The pointer and the output it is bound to (absolute moves land on it).
    pointer: RefCell<(Option<usize>, zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1)>,
    keyboard: zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
    keymap: RefCell<Keymap>,
    depressed: Cell<u32>,
    locked: Cell<u32>,
    started: Instant,
}

impl WlrInput {
    pub(crate) fn connect() -> Result<Self, String> {
        let unavailable = |error: &dyn std::fmt::Display| {
            format!("This desktop cannot be controlled from the device: {error}")
        };
        let connection = Connection::connect_to_env().map_err(|e| unavailable(&e))?;
        let (globals, mut queue) =
            registry_queue_init::<Outputs>(&connection).map_err(|e| unavailable(&e))?;
        let handle = queue.handle();
        let pointers = globals
            .bind::<zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, _, _>(
                &handle,
                1..=2,
                (),
            )
            .map_err(|e| unavailable(&e))?;
        let keyboards = globals
            .bind::<zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1, _, _>(
                &handle,
                1..=1,
                (),
            )
            .map_err(|e| unavailable(&e))?;
        let seat = globals
            .bind::<wl_seat::WlSeat, _, _>(&handle, 1..=1, ())
            .map_err(|e| unavailable(&e))?;
        let xdg = globals
            .bind::<zxdg_output_manager_v1::ZxdgOutputManagerV1, _, _>(&handle, 1..=3, ())
            .ok();
        let mut state = Outputs::default();
        for global in globals.contents().clone_list() {
            if global.interface != "wl_output" {
                continue;
            }
            let index = state.0.len();
            let output = globals.registry().bind::<wl_output::WlOutput, _, _>(
                global.name,
                global.version.min(4),
                &handle,
                index,
            );
            if let Some(xdg) = &xdg {
                xdg.get_xdg_output(&output, &handle, index);
            }
            state.0.push(Output {
                output: Some(output),
                ..Output::default()
            });
        }
        let keyboard = keyboards.create_virtual_keyboard(&seat, &handle, ());
        let pointer = pointers.create_virtual_pointer(Some(&seat), &handle, ());
        queue.roundtrip(&mut state).map_err(|e| unavailable(&e))?;
        queue.roundtrip(&mut state).map_err(|e| unavailable(&e))?;
        let input = Self {
            connection,
            queue: RefCell::new(queue),
            state: RefCell::new(state),
            handle,
            seat: Some(seat),
            pointers,
            pointer: RefCell::new((None, pointer)),
            keyboard,
            keymap: RefCell::new(Keymap::new()),
            depressed: Cell::new(0),
            locked: Cell::new(0),
            started: Instant::now(),
        };
        input.upload_keymap()?;
        input.flush()?;
        Ok(input)
    }

    fn time(&self) -> u32 {
        self.started.elapsed().as_millis() as u32
    }

    fn flush(&self) -> Result<(), String> {
        self.connection
            .flush()
            .map_err(|error| format!("The desktop stopped taking input: {error}"))?;
        // Reads nothing that matters; keeps a protocol error from hiding.
        let _ = self
            .queue
            .borrow_mut()
            .dispatch_pending(&mut self.state.borrow_mut());
        Ok(())
    }

    fn upload_keymap(&self) -> Result<(), String> {
        let mut text = self.keymap.borrow().text().into_bytes();
        text.push(0);
        let fd = unsafe { libc::memfd_create(c"desklink-keymap".as_ptr(), libc::MFD_CLOEXEC) };
        if fd < 0 {
            return Err(format!(
                "Could not make the keyboard map: {}",
                std::io::Error::last_os_error()
            ));
        }
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        std::fs::File::from(fd.try_clone().map_err(|e| e.to_string())?)
            .write_all(&text)
            .map_err(|error| format!("Could not make the keyboard map: {error}"))?;
        // 1: XKB_V1.
        self.keyboard.keymap(1, fd.as_fd(), text.len() as u32);
        Ok(())
    }

    /// Binds the pointer to the output showing `stream` (absolute moves are in
    /// that output's logical coordinates).
    fn pointer_for(
        &self,
        stream: &PortalStream,
        position: Option<(i32, i32)>,
    ) -> zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1 {
        let wanted = output_for(
            &self.state.borrow().0,
            (stream.width, stream.height),
            position,
        );
        let mut slot = self.pointer.borrow_mut();
        if slot.0 != wanted && self.pointers.version() >= 2 {
            let output = wanted.and_then(|i| self.state.borrow().0[i].output.clone());
            let pointer = self.pointers.create_virtual_pointer_with_output(
                self.seat.as_ref(),
                output.as_ref(),
                &self.handle,
                (),
            );
            slot.1.destroy();
            *slot = (wanted, pointer);
        }
        slot.1.clone()
    }

    pub(crate) fn motion(&self, dx: f64, dy: f64) -> Result<(), String> {
        let pointer = self.pointer.borrow().1.clone();
        pointer.motion(self.time(), dx, dy);
        pointer.frame();
        self.flush()
    }

    pub(crate) fn motion_absolute(
        &self,
        stream: &PortalStream,
        position: Option<(i32, i32)>,
        x: f64,
        y: f64,
    ) -> Result<(), String> {
        let pointer = self.pointer_for(stream, position);
        let (width, height) = (stream.width.max(1) as u32, stream.height.max(1) as u32);
        let x = x.clamp(0.0, f64::from(width - 1)) as u32;
        let y = y.clamp(0.0, f64::from(height - 1)) as u32;
        pointer.motion_absolute(self.time(), x, y, width, height);
        pointer.frame();
        self.flush()
    }

    pub(crate) fn button(&self, evdev_button: i32, pressed: bool) -> Result<(), String> {
        let pointer = self.pointer.borrow().1.clone();
        let state = if pressed {
            wl_pointer::ButtonState::Pressed
        } else {
            wl_pointer::ButtonState::Released
        };
        pointer.button(self.time(), evdev_button.max(0) as u32, state);
        pointer.frame();
        self.flush()
    }

    pub(crate) fn axis(&self, dx: f64, dy: f64, finish: bool) -> Result<(), String> {
        let pointer = self.pointer.borrow().1.clone();
        let time = self.time();
        pointer.axis_source(wl_pointer::AxisSource::Finger);
        if finish {
            pointer.axis_stop(time, wl_pointer::Axis::VerticalScroll);
            pointer.axis_stop(time, wl_pointer::Axis::HorizontalScroll);
        } else {
            if dy != 0.0 {
                pointer.axis(time, wl_pointer::Axis::VerticalScroll, dy);
            }
            if dx != 0.0 {
                pointer.axis(time, wl_pointer::Axis::HorizontalScroll, dx);
            }
        }
        pointer.frame();
        self.flush()
    }

    pub(crate) fn key(&self, keysym: i32, pressed: bool) -> Result<(), String> {
        let keysym = keysym as u32;
        let key = if pressed {
            let (key, changed) = self.keymap.borrow_mut().key(keysym);
            if changed {
                self.upload_keymap()?;
            }
            key
        } else {
            match self.keymap.borrow().known(keysym) {
                Some(key) => key,
                // Never pressed through this keymap: nothing to release.
                None => return Ok(()),
            }
        };
        self.keyboard.key(self.time(), key, u32::from(pressed));
        if let Some((bit, _)) = modifier(keysym) {
            if bit == LOCK {
                if pressed {
                    self.locked.set(self.locked.get() ^ LOCK);
                }
            } else if pressed {
                self.depressed.set(self.depressed.get() | bit);
            } else {
                self.depressed.set(self.depressed.get() & !bit);
            }
            self.keyboard
                .modifiers(self.depressed.get(), 0, self.locked.get(), 0);
        }
        self.flush()
    }
}

impl Drop for WlrInput {
    fn drop(&mut self) {
        // Nothing stays held when the share ends.
        if self.depressed.get() != 0 {
            self.keyboard.modifiers(0, 0, self.locked.get(), 0);
        }
        self.pointer.borrow().1.destroy();
        self.keyboard.destroy();
        let _ = self.connection.flush();
    }
}

/// The portal's picture with the compositor's input.
pub(crate) struct WlrDesktop {
    pub(crate) screen: RemoteDesktopPortal,
    pub(crate) input: WlrInput,
}

impl DesktopSession for WlrDesktop {
    fn active(&self) -> PortalStream {
        self.screen.active()
    }
    fn stream_count(&self) -> usize {
        self.screen.stream_count()
    }
    fn next_stream(&self) -> PortalStream {
        self.screen.next_stream()
    }
    fn knows_active_pixels(&self) -> bool {
        self.screen.knows_active_pixels()
    }
    fn settle_input(&self, cancel: &AtomicBool) {
        self.screen.settle_input(cancel);
    }
    fn set_active_pixels(&self, size: (i32, i32)) {
        self.screen.set_active_pixels(size);
    }
    fn is_session_closed(&self) -> bool {
        self.screen.is_session_closed()
    }
    fn pointer_motion(&self, dx: f64, dy: f64) -> Result<(), String> {
        self.input.motion(dx, dy)
    }
    fn pointer_motion_absolute(&self, x: f64, y: f64) -> Result<(), String> {
        let stream = self.screen.active();
        self.input
            .motion_absolute(&stream, self.screen.active_position(), x, y)
    }
    fn pointer_button(&self, evdev_button: i32, pressed: bool) -> Result<(), String> {
        self.input.button(evdev_button, pressed)
    }
    fn pointer_axis(&self, dx: f64, dy: f64, finish: bool) -> Result<(), String> {
        self.input.axis(dx, dy, finish)
    }
    fn keyboard_keysym(&self, keysym: i32, pressed: bool) -> Result<(), String> {
        self.input.key(keysym, pressed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_both_protocols() {
        let names = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(has_both(&names(&[
            "wl_seat",
            "zwlr_virtual_pointer_manager_v1",
            "zwp_virtual_keyboard_manager_v1"
        ])));
        assert!(!has_both(&names(&["zwlr_virtual_pointer_manager_v1"])));
        assert!(!has_both(&names(&["zwp_virtual_keyboard_manager_v1"])));
    }

    #[test]
    fn keymap_gives_each_keysym_one_key_and_grows_when_needed() {
        let mut map = Keymap::new();
        let (a, changed) = map.key(0x61);
        assert!(!changed, "letters are in the starting keymap");
        assert_eq!(map.key(0x61), (a, false));
        let (euro, changed) = map.key(0x20ac);
        assert!(changed);
        assert_eq!(map.known(0x20ac), Some(euro));
        let text = map.text();
        assert!(text.contains("[ 0x20ac ]"));
        assert!(text.contains("modifier_map Shift"));
        assert!(text.contains(&format!("<K{}> = {};", euro + 8, euro + 8)));
        // Full: starts again from the seed plus the new keysym, within 255.
        for keysym in 0x1000100..0x1000200 {
            let (key, _) = map.key(keysym);
            assert!(key + 8 <= 255);
        }
    }

    #[test]
    fn the_shared_output_is_found_by_position_then_size() {
        let out = |position, logical, pixels| Output {
            output: None,
            position: Some(position),
            logical: Some(logical),
            pixels: Some(pixels),
        };
        let outputs = [
            out((0, 0), (1280, 800), (2560, 1600)),
            out((1280, 0), (1920, 1080), (1920, 1080)),
        ];
        assert_eq!(output_for(&outputs, (1920, 1080), None), Some(1));
        assert_eq!(output_for(&outputs, (2560, 1600), None), Some(0));
        // Hyprland's portal puts every screen at (0, 0): the size decides.
        assert_eq!(output_for(&outputs, (1920, 1080), Some((0, 0))), Some(1));
        // A size no output has (rounded scaling): the position decides.
        assert_eq!(output_for(&outputs, (1921, 1080), Some((1280, 0))), Some(1));
        let twins = [
            out((0, 0), (1920, 1080), (1920, 1080)),
            out((1920, 0), (1920, 1080), (1920, 1080)),
        ];
        assert_eq!(output_for(&twins, (1920, 1080), Some((1920, 0))), Some(1));
        assert_eq!(output_for(&outputs[..1], (999, 999), None), Some(0));
    }

    /// Drives a real compositor: run under a wlroots session with a window
    /// that logs what it receives (`DESKLINK_WLR_LIVE=1`, see `docs/LINUX-COMPAT.md`).
    #[test]
    #[ignore = "needs a running wlroots compositor"]
    fn live_pointer_and_keyboard() {
        use super::super::remote_desktop_portal::PortalInputAction as Action;
        struct Direct(WlrInput, PortalStream);
        impl DesktopSession for Direct {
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
            fn pointer_axis(&self, dx: f64, dy: f64, finish: bool) -> Result<(), String> {
                self.0.axis(dx, dy, finish)
            }
            fn keyboard_keysym(&self, keysym: i32, pressed: bool) -> Result<(), String> {
                self.0.key(keysym, pressed)
            }
        }
        assert!(offered(), "the compositor offers both protocols");
        let stream = PortalStream {
            node_id: 1,
            width: 1280,
            height: 720,
            pipewire_serial: None,
        };
        let desk = Direct(WlrInput::connect().unwrap(), stream);
        let pause = || std::thread::sleep(std::time::Duration::from_millis(150));
        desk.apply(Action::AbsoluteMotion(640.0, 360.0)).unwrap();
        pause();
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
        pause();
        desk.apply(Action::TypeText {
            text: "Hi é!".into(),
            modifiers: 0,
        })
        .unwrap();
        pause();
        // Ctrl+A as the phone's shortcut keys send it.
        desk.apply(Action::Key {
            keysym: 0xffe3,
            pressed: true,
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
        desk.apply(Action::Key {
            keysym: 0xffe3,
            pressed: false,
        })
        .unwrap();
        desk.apply(Action::Scroll(0.0, 30.0)).unwrap();
        desk.release_all();
        desk.apply(Action::AbsoluteMotion(100.0, 50.0)).unwrap();
        pause();
    }

    #[test]
    fn modifiers_map_to_their_xkb_bits() {
        assert_eq!(modifier(0xffe1).unwrap().0, SHIFT);
        assert_eq!(modifier(0xffe4).unwrap().0, CONTROL);
        assert_eq!(modifier(0xffe9).unwrap().0, MOD1);
        assert_eq!(modifier(0xffeb).unwrap().0, MOD4);
        assert!(modifier(0x61).is_none());
    }
}
