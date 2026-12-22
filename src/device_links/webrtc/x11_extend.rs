//! The device as a second display on X11 desktops (Xfce, Cinnamon, MATE,
//! Plasma on X11). The X screen is made wider and a spare, unplugged video
//! output (an HDMI or DisplayPort with nothing in it) is switched on there at
//! the device's size, so the window manager and panels treat it as a screen
//! and the X server lets the pointer in (it keeps the pointer on areas an
//! output shows: a RandR monitor with no output was unreachable). `ximagesrc`
//! reads that area and XTest types into it (`x11_desktop`). The output is
//! switched off and the screen goes back to its old size when the share ends.
//!
//! X11 has no per-monitor scale, so the monitor is made at the logical size
//! a scaled monitor would have (`virtual_display::pick_scale`) and the
//! picture is enlarged to the device's pixels on the way.
//!
//! Like every X11 share, nothing asks at the desk: only a device approved
//! here may extend.

use x11rb::connection::Connection;
use x11rb::protocol::randr::{self, ConnectionExt as _};
use x11rb::protocol::xproto;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::remote_desktop_portal::{DesktopSession, PortalStream};
use super::x11_desktop::X11Desktop;

/// An X screen's width, height (pixels) and width, height (mm).
type ScreenSize = (u16, u16, u32, u32);

/// The handle a share carries for an area of the X screen.
pub(crate) struct X11Region {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
}

/// Whether this X server has a spare output to show the device's screen
/// on, and room to grow.
pub(crate) fn supported() -> bool {
    let set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    if !set("DISPLAY") || set("WAYLAND_DISPLAY") {
        return false;
    }
    let Ok((conn, screen)) = x11rb::connect(None) else {
        return false;
    };
    let root = conn.setup().roots[screen].clone();
    room(&conn, &root, (540, 1200)).is_ok() && spare_output(&conn, root.root).is_ok()
}

/// The screen's size now and its new size with `size` added on the right.
fn room(
    conn: &RustConnection,
    root: &xproto::Screen,
    size: (i32, i32),
) -> Result<(ScreenSize, (u16, u16)), String> {
    let version = conn
        .randr_query_version(1, 2)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .ok_or("This X server has no RandR")?;
    if (version.major_version, version.minor_version) < (1, 2) {
        return Err("This X server's RandR is older than 1.2".into());
    }
    let range = conn
        .randr_get_screen_size_range(root.root)
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| e.to_string())?;
    let now = (
        root.width_in_pixels,
        root.height_in_pixels,
        u32::from(root.width_in_millimeters),
        u32::from(root.height_in_millimeters),
    );
    let width = i32::from(now.0) + size.0;
    let height = i32::from(now.1).max(size.1);
    if width > i32::from(range.max_width) || height > i32::from(range.max_height) {
        return Err(format!(
            "The X screen cannot grow to {width}x{height} (at most {}x{})",
            range.max_width, range.max_height
        ));
    }
    Ok((now, (width as u16, height as u16)))
}

/// An unplugged output and a free CRTC that can drive it.
fn spare_output(
    conn: &RustConnection,
    root: xproto::Window,
) -> Result<(randr::Output, randr::Crtc, u32), String> {
    let fail = |e: &dyn std::fmt::Display| e.to_string();
    let resources = conn
        .randr_get_screen_resources_current(root)
        .map_err(|e| fail(&e))?
        .reply()
        .map_err(|e| fail(&e))?;
    let stamp = resources.config_timestamp;
    let mut busy = Vec::new();
    for crtc in &resources.crtcs {
        let info = conn
            .randr_get_crtc_info(*crtc, stamp)
            .map_err(|e| fail(&e))?
            .reply()
            .map_err(|e| fail(&e))?;
        if info.mode != 0 || !info.outputs.is_empty() {
            busy.push(*crtc);
        }
    }
    for output in &resources.outputs {
        let info = conn
            .randr_get_output_info(*output, stamp)
            .map_err(|e| fail(&e))?
            .reply()
            .map_err(|e| fail(&e))?;
        if info.connection == randr::Connection::CONNECTED || info.crtc != 0 {
            continue;
        }
        if let Some(crtc) = info.crtcs.iter().find(|crtc| !busy.contains(crtc)) {
            return Ok((*output, *crtc, stamp));
        }
    }
    Err(
        "This computer's graphics card has no free video output to show the device's screen on \
         (an unused HDMI or DisplayPort)"
            .into(),
    )
}

/// A 60 Hz mode of `width` x `height` with plain blanking.
fn mode_info(width: u16, height: u16, name_len: u16) -> randr::ModeInfo {
    let (htotal, vtotal) = (width + 160, height + 30);
    randr::ModeInfo {
        id: 0,
        width,
        height,
        dot_clock: u32::from(htotal) * u32::from(vtotal) * 60,
        hsync_start: width + 48,
        hsync_end: width + 80,
        htotal,
        hskew: 0,
        vsync_start: height + 3,
        vsync_end: height + 8,
        vtotal,
        name_len,
        mode_flags: randr::ModeFlag::HSYNC_POSITIVE | randr::ModeFlag::VSYNC_NEGATIVE,
    }
}

/// A mode's name says which DeskLink made it, so one left by a process that died is known.
fn mode_name(pid: u32, width: i32, height: i32) -> String {
    format!("{MODE_PREFIX}{pid}-{width}x{height}")
}

const MODE_PREFIX: &str = "DESKLINK-";

fn is_leftover(name: &str, pid: u32) -> bool {
    name.strip_prefix(MODE_PREFIX)
        .is_some_and(|rest| rest.split('-').next() != Some(pid.to_string().as_str()))
}

/// Removes the screen of a DeskLink that died while a device was extended: X keeps the output, the
/// mode and the wide screen. Best effort: what cannot be undone is left as it is.
fn clear_leftovers(conn: &RustConnection, root: xproto::Window, pid: u32) {
    let Some(resources) = conn
        .randr_get_screen_resources_current(root)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
    else {
        return;
    };
    let mut names = resources.names.as_slice();
    let mut old = Vec::new();
    for mode in &resources.modes {
        let (name, rest) = names.split_at(usize::from(mode.name_len).min(names.len()));
        names = rest;
        if is_leftover(&String::from_utf8_lossy(name), pid) {
            old.push(mode.id);
        }
    }
    if old.is_empty() {
        return;
    }
    // Where the screens that stay reach to.
    let (mut width, mut height) = (0u16, 0u16);
    let mut switched_off = false;
    for crtc in &resources.crtcs {
        let Some(info) = conn
            .randr_get_crtc_info(*crtc, resources.config_timestamp)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
        else {
            continue;
        };
        if old.contains(&info.mode) {
            let off =
                conn.randr_set_crtc_config(*crtc, 0, 0, 0, 0, 0, randr::Rotation::ROTATE0, &[]);
            switched_off |= off.is_ok_and(|cookie| cookie.reply().is_ok());
        } else if info.mode != 0 {
            width = width.max((info.x.max(0) as u16).saturating_add(info.width));
            height = height.max((info.y.max(0) as u16).saturating_add(info.height));
        }
    }
    if switched_off && width > 0 && height > 0 {
        let screen = conn.setup().roots.iter().find(|screen| screen.root == root);
        if let Some(screen) = screen {
            let mm = |px: u16, old_px: u16, old_mm: u16| {
                (u32::from(px) * u32::from(old_mm.max(1)) / u32::from(old_px.max(1))).max(1)
            };
            let _ = conn.randr_set_screen_size(
                root,
                width,
                height,
                mm(width, screen.width_in_pixels, screen.width_in_millimeters),
                mm(
                    height,
                    screen.height_in_pixels,
                    screen.height_in_millimeters,
                ),
            );
        }
    }
    for output in &resources.outputs {
        let info = conn
            .randr_get_output_info(*output, resources.config_timestamp)
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        for mode in info
            .iter()
            .flat_map(|info| &info.modes)
            .filter(|mode| old.contains(mode))
        {
            let _ = conn.randr_delete_output_mode(*output, *mode);
        }
    }
    for mode in old {
        let _ = conn.randr_destroy_mode(mode);
    }
    // A round trip, so all of it has happened before the next connection reads the screen.
    let _ = conn.sync();
}

/// [`clear_leftovers`] when DeskLink starts: a screen nobody sees must not
/// wait for the next Extend to go.
pub(crate) fn clear_dead() {
    if let Ok((conn, screen)) = x11rb::connect(None) {
        clear_leftovers(&conn, conn.setup().roots[screen].root, std::process::id());
    }
}

/// The device's screen as a monitor right of the others.
pub(crate) struct X11Extend {
    conn: RustConnection,
    root: xproto::Window,
    output: randr::Output,
    crtc: randr::Crtc,
    mode: randr::Mode,
    old: ScreenSize,
    region: (i32, i32, i32, i32),
    input: X11Desktop,
}

impl X11Extend {
    pub(crate) fn start(pixels: (i32, i32)) -> Result<Self, String> {
        let scale = super::virtual_display::pick_scale(pixels, &[1.0, 1.5, 2.0, 2.5, 3.0]);
        let (width, height) = super::virtual_display::logical_size(pixels, scale);
        let (conn, screen) = x11rb::connect(None)
            .map_err(|error| format!("DeskLink could not open the X display: {error}"))?;
        clear_leftovers(&conn, conn.setup().roots[screen].root, std::process::id());
        // Read again: the setup's sizes are from before the leftovers went.
        let (conn, screen) = x11rb::connect(None)
            .map_err(|error| format!("DeskLink could not open the X display: {error}"))?;
        let root = conn.setup().roots[screen].clone();
        let (output, crtc, _) = spare_output(&conn, root.root)?;
        let (old, new) = room(&conn, &root, (width, height))?;
        let mm = |pixels: u16, old_px: u16, old_mm: u32| {
            (u64::from(pixels) * u64::from(old_mm.max(1)) / u64::from(old_px.max(1))) as u32
        };
        let x = i32::from(old.0);
        let name = mode_name(std::process::id(), width, height);
        let mode = conn
            .randr_create_mode(
                root.root,
                mode_info(width as u16, height as u16, name.len() as u16),
                name.as_bytes(),
            )
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|error| format!("The X server refused the device's screen size: {error:?}"))?
            .mode;
        let undo = |conn: &RustConnection, step: u8| {
            if step >= 3 {
                let _ =
                    conn.randr_set_crtc_config(crtc, 0, 0, 0, 0, 0, randr::Rotation::ROTATE0, &[]);
            }
            if step >= 2 {
                let _ = conn.randr_set_screen_size(root.root, old.0, old.1, old.2, old.3);
            }
            if step >= 1 {
                let _ = conn.randr_delete_output_mode(output, mode);
            }
            let _ = conn.randr_destroy_mode(mode);
            let _ = conn.flush();
        };
        if let Err(error) = conn
            .randr_add_output_mode(output, mode)
            .map_err(|e| e.to_string())
            .and_then(|cookie| cookie.check().map_err(|error| format!("{error:?}")))
        {
            undo(&conn, 0);
            return Err(format!(
                "The spare output refused the device's screen size: {error}"
            ));
        }
        if let Err(error) = conn
            .randr_set_screen_size(
                root.root,
                new.0,
                new.1,
                mm(new.0, old.0, old.2),
                mm(new.1, old.1, old.3),
            )
            .map_err(|e| e.to_string())
            .and_then(|cookie| cookie.check().map_err(|error| format!("{error:?}")))
        {
            undo(&conn, 1);
            return Err(format!("The X screen could not be made wider: {error}"));
        }
        let stamp = conn
            .randr_get_screen_resources_current(root.root)
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?
            .config_timestamp;
        let set = conn
            .randr_set_crtc_config(
                crtc,
                0,
                stamp,
                x as i16,
                0,
                mode,
                randr::Rotation::ROTATE0,
                &[output],
            )
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string());
        match set {
            Ok(reply) if reply.status == randr::SetConfig::SUCCESS => {}
            Ok(reply) => {
                undo(&conn, 2);
                return Err(format!(
                    "The graphics card would not switch on a spare output ({:?})",
                    reply.status
                ));
            }
            Err(error) => {
                undo(&conn, 2);
                return Err(format!(
                    "The graphics card would not switch on a spare output: {error}"
                ));
            }
        }
        let restore = |conn: &RustConnection| undo(conn, 3);
        let input = match X11Desktop::connect() {
            Ok(input) if input.can_control() => input,
            Ok(_) => {
                restore(&conn);
                return Err(
                    "This X server has no XTest, so the device could not use the screen".into(),
                );
            }
            Err(error) => {
                restore(&conn);
                return Err(error);
            }
        };
        Ok(Self {
            conn,
            root: root.root,
            output,
            crtc,
            mode,
            old,
            region: (x, 0, width, height),
            input,
        })
    }

    pub(crate) fn region(&self) -> X11Region {
        let (x, y, width, height) = self.region;
        X11Region {
            x,
            y,
            width,
            height,
        }
    }
}

impl Drop for X11Extend {
    fn drop(&mut self) {
        let _ = self.conn.randr_set_crtc_config(
            self.crtc,
            0,
            0,
            0,
            0,
            0,
            randr::Rotation::ROTATE0,
            &[],
        );
        let (width, height, mm_w, mm_h) = self.old;
        let _ = self
            .conn
            .randr_set_screen_size(self.root, width, height, mm_w, mm_h);
        let _ = self.conn.randr_delete_output_mode(self.output, self.mode);
        let _ = self.conn.randr_destroy_mode(self.mode);
        let _ = self.conn.flush();
    }
}

impl DesktopSession for X11Extend {
    fn active(&self) -> PortalStream {
        PortalStream {
            node_id: 0,
            width: self.region.2,
            height: self.region.3,
            pipewire_serial: None,
        }
    }
    fn stream_count(&self) -> usize {
        1
    }
    fn next_stream(&self) -> PortalStream {
        self.active()
    }
    fn knows_active_pixels(&self) -> bool {
        true
    }
    fn set_active_pixels(&self, _: (i32, i32)) {}
    fn is_session_closed(&self) -> bool {
        self.input.is_session_closed()
    }
    fn pointer_motion(&self, dx: f64, dy: f64) -> Result<(), String> {
        self.input.pointer_motion(dx, dy)
    }
    fn pointer_motion_absolute(&self, x: f64, y: f64) -> Result<(), String> {
        let (left, top, width, height) = self.region;
        self.input.move_to(
            left + (x.round() as i32).clamp(0, width - 1),
            top + (y.round() as i32).clamp(0, height - 1),
        )
    }
    fn pointer_button(&self, button: i32, pressed: bool) -> Result<(), String> {
        self.input.pointer_button(button, pressed)
    }
    fn pointer_axis(&self, dx: f64, dy: f64, finish: bool) -> Result<(), String> {
        self.input.pointer_axis(dx, dy, finish)
    }
    fn keyboard_keysym(&self, keysym: i32, pressed: bool) -> Result<(), String> {
        self.input.keyboard_keysym(keysym, pressed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use x11rb::protocol::xproto::ConnectionExt as _;

    #[test]
    fn only_another_process_leaves_a_leftover() {
        assert!(is_leftover(&mode_name(41, 540, 1200), 42));
        assert!(!is_leftover(&mode_name(42, 540, 1200), 42));
        // The name before the pid was in it.
        assert!(is_leftover("DESKLINK-540x1200", 42));
        assert!(!is_leftover("1920x1080", 42));
    }

    /// Any X server with RandR will do (Xvfb): the dead process's mode goes, ours and others stay.
    #[test]
    #[ignore = "needs an X server"]
    fn live_leftover_modes_are_removed() {
        let (conn, screen) = x11rb::connect(None).unwrap();
        let root = conn.setup().roots[screen].root;
        for name in [mode_name(41, 540, 1200), mode_name(42, 540, 1200)] {
            conn.randr_create_mode(
                root,
                mode_info(540, 1200, name.len() as u16),
                name.as_bytes(),
            )
            .unwrap()
            .reply()
            .unwrap();
        }
        let names = || {
            let reply = conn
                .randr_get_screen_resources_current(root)
                .unwrap()
                .reply()
                .unwrap();
            String::from_utf8_lossy(&reply.names).into_owned()
        };
        assert!(names().contains("DESKLINK-41-") && names().contains("DESKLINK-42-"));
        clear_leftovers(&conn, root, 42);
        assert!(!names().contains("DESKLINK-41-") && names().contains("DESKLINK-42-"));
    }

    /// A real X server with a spare output (Xorg on a laptop with an empty
    /// HDMI port; Xvfb and Xvnc have none): the output comes on right of the
    /// screen at the logical size, the pointer can go there, and everything
    /// is as before afterwards.
    #[test]
    #[ignore = "needs an X server with a spare output"]
    fn live_output_comes_and_goes() {
        let (conn, screen) = x11rb::connect(None).unwrap();
        let root = conn.setup().roots[screen].clone();
        let before = (root.width_in_pixels, root.height_in_pixels);
        let extend = X11Extend::start((1080, 2400)).unwrap();
        let crtc = conn
            .randr_get_crtc_info(extend.crtc, 0)
            .unwrap()
            .reply()
            .unwrap();
        assert_eq!(i32::from(crtc.x), i32::from(before.0));
        assert_eq!(
            (i32::from(crtc.width), i32::from(crtc.height)),
            (extend.region.2, extend.region.3)
        );
        extend.pointer_motion_absolute(10.0, 20.0).unwrap();
        let pointer = conn.query_pointer(root.root).unwrap().reply().unwrap();
        assert_eq!(
            (i32::from(pointer.root_x), i32::from(pointer.root_y)),
            (i32::from(before.0) + 10, 20)
        );
        drop(extend);
        let (conn, screen) = x11rb::connect(None).unwrap();
        let root = &conn.setup().roots[screen];
        assert_eq!((root.width_in_pixels, root.height_in_pixels), before);
    }
}
