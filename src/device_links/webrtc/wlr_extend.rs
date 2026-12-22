//! The device as a second display on sway and Hyprland (F2 Extend), whose
//! portal cannot add a monitor. The compositor makes a headless output of
//! the device's size (`swaymsg create_output`, `hyprctl output create
//! headless`), placed right of the others and scaled like GNOME's (see
//! `virtual_display::pick_scale`); its frames are read with wlr-screencopy
//! (`screen::wlr_capture`) and input goes through the virtual pointer and
//! keyboard (`wlr_input`). The output is removed when the share ends, and
//! by name when DeskLink next starts if it died first.
//!
//! Neither compositor asks anybody, so only a device approved at this desk
//! (Remote Control → Approve…) may extend it.

use std::collections::HashSet;
use std::process::Command;
use std::sync::Mutex;

use super::remote_desktop_portal::{DesktopSession, PortalStream};
use super::wlr_input::WlrInput;

/// The name of an output DeskLink makes on Hyprland, which lets it be
/// chosen (sway's is found as the one that appeared).
const PREFIX: &str = "DESKLINK-";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Compositor {
    Sway,
    Hyprland,
}

fn compositor() -> Option<Compositor> {
    let set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    if set("SWAYSOCK") {
        Some(Compositor::Sway)
    } else if set("HYPRLAND_INSTANCE_SIGNATURE") {
        Some(Compositor::Hyprland)
    } else {
        None
    }
}

/// Whether this desktop can extend through its compositor.
pub(crate) fn supported() -> bool {
    // The portal is not asked: neither compositor's can add a monitor.
    compositor().is_some() && super::wlr_input::offered()
}

/// One output: name, logical place and size.
#[derive(Debug, Clone, PartialEq)]
struct Output {
    name: String,
    rect: (i32, i32, i32, i32),
}

fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let output = flatpak_host(program)
        .args(args)
        .output()
        .map_err(|error| format!("Could not run {program}: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "{program} {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The compositor's tool, on the host when DeskLink is a Flatpak.
fn flatpak_host(program: &str) -> Command {
    if std::path::Path::new("/.flatpak-info").exists() {
        let mut command = Command::new("flatpak-spawn");
        command.args(["--host", program]);
        command
    } else {
        Command::new(program)
    }
}

fn outputs(kind: Compositor) -> Result<Vec<Output>, String> {
    let json: serde_json::Value = serde_json::from_str(&match kind {
        Compositor::Sway => run("swaymsg", &["-t", "get_outputs", "-r"])?,
        Compositor::Hyprland => run("hyprctl", &["monitors", "-j"])?,
    })
    .map_err(|error| format!("The desktop's output list was unreadable: {error}"))?;
    Ok(parse_outputs(kind, &json))
}

fn parse_outputs(kind: Compositor, json: &serde_json::Value) -> Vec<Output> {
    let int = |value: &serde_json::Value, key: &str| {
        value.get(key).and_then(|v| v.as_f64()).unwrap_or(0.0)
    };
    json.as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let name = entry.get("name")?.as_str()?.to_string();
            let rect = match kind {
                Compositor::Sway => {
                    let rect = entry.get("rect")?;
                    (
                        int(rect, "x"),
                        int(rect, "y"),
                        int(rect, "width"),
                        int(rect, "height"),
                    )
                }
                // Hyprland gives pixels, the scale and the turn.
                Compositor::Hyprland => {
                    let scale = int(entry, "scale").max(1.0);
                    let (mut width, mut height) = (int(entry, "width"), int(entry, "height"));
                    // The size is the panel's own: a quarter turn (an odd
                    // transform) swaps it on the desktop.
                    if int(entry, "transform") as i64 % 2 == 1 {
                        std::mem::swap(&mut width, &mut height);
                    }
                    (
                        int(entry, "x"),
                        int(entry, "y"),
                        width / scale,
                        height / scale,
                    )
                }
            };
            Some(Output {
                name,
                rect: (
                    rect.0 as i32,
                    rect.1 as i32,
                    rect.2.round() as i32,
                    rect.3.round() as i32,
                ),
            })
        })
        .collect()
}

/// The device's screen as an output of the compositor.
pub(crate) struct WlrExtend {
    made: Made,
    stream: PortalStream,
    position: (i32, i32),
    input: WlrInput,
}

/// The outputs this process has made and not removed. Held while one is
/// made, so two devices extending at once do not take each other's.
static MADE: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn made() -> std::sync::MutexGuard<'static, Option<HashSet<String>>> {
    MADE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// An output of this process: removed when dropped, on any way out.
struct Made {
    kind: Compositor,
    name: String,
}

impl Made {
    /// Notes the output (a file by its name) for the next run, should this one die.
    fn new(kind: Compositor, name: String, list: &mut Option<HashSet<String>>) -> Self {
        let _ = std::fs::create_dir_all(leftover_dir());
        let _ = std::fs::write(leftover_dir().join(&name), "");
        list.get_or_insert_default().insert(name.clone());
        Self { kind, name }
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        remove(self.kind, &self.name);
        if let Some(list) = made().as_mut() {
            list.remove(&self.name);
        }
    }
}

/// Removes the outputs of a DeskLink that died mid-share: windows and the
/// pointer could go to a screen nobody sees. Run when DeskLink starts.
pub(crate) fn clear_leftovers() {
    let Some(kind) = compositor() else {
        return;
    };
    let mine = made();
    let old = leftovers(&leftover_dir(), mine.as_ref());
    if old.is_empty() {
        return;
    }
    let there = outputs(kind).unwrap_or_default();
    for name in old {
        if there.iter().any(|output| output.name == name) {
            remove(kind, &name);
        } else {
            let _ = std::fs::remove_file(leftover_dir().join(&name));
        }
    }
}

/// The outputs noted in `dir` that are not this process's own.
fn leftovers(dir: &std::path::Path, mine: Option<&HashSet<String>>) -> Vec<String> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| mine.is_none_or(|mine| !mine.contains(name)))
        .collect()
}

impl WlrExtend {
    /// Makes an output of `pixels` right of the others.
    pub(crate) fn start(pixels: (i32, i32)) -> Result<Self, String> {
        let kind = compositor().ok_or("This desktop cannot add a screen for the device")?;
        let mut list = made();
        let before = outputs(kind)?;
        let right = before
            .iter()
            .map(|o| o.rect.0 + o.rect.2)
            .max()
            .unwrap_or(0);
        let scale = super::virtual_display::pick_scale(pixels, &even_scales(pixels));
        let mode = format!("{}x{}", pixels.0, pixels.1);
        let own = match kind {
            Compositor::Sway => {
                run("swaymsg", &["create_output"])?;
                let name = outputs(kind)?
                    .into_iter()
                    .find(|o| !before.iter().any(|b| b.name == o.name))
                    .ok_or("sway made no new output")?
                    .name;
                Made::new(kind, name, &mut list)
            }
            Compositor::Hyprland => {
                static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
                let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let name = format!("{PREFIX}{}-{next}", std::process::id());
                run("hyprctl", &["output", "create", "headless", &name])?;
                Made::new(kind, name, &mut list)
            }
        };
        // Let go before anything below can fail: dropping `own` takes the lock.
        drop(list);
        let name = own.name.as_str();
        match kind {
            Compositor::Sway => run(
                "swaymsg",
                &[
                    "--",
                    "output",
                    name,
                    "mode",
                    "--custom",
                    &format!("{mode}@60Hz"),
                    "scale",
                    &scale.to_string(),
                    "position",
                    &right.to_string(),
                    "0",
                ],
            )?,
            Compositor::Hyprland => hyprland_mode(name, &mode, scale)?,
        };
        let shown = outputs(kind)?
            .into_iter()
            .find(|o| o.name == name)
            .ok_or("The new screen is gone")?;
        let input = WlrInput::connect()?;
        Ok(Self {
            stream: PortalStream {
                node_id: 1,
                width: shown.rect.2.max(1),
                height: shown.rect.3.max(1),
                pipewire_serial: None,
            },
            position: (shown.rect.0, shown.rect.1),
            made: own,
            input,
        })
    }

    pub(crate) fn output_name(&self) -> &str {
        &self.made.name
    }

    pub(crate) fn logical_size(&self) -> (i32, i32) {
        (self.stream.width, self.stream.height)
    }
}

/// The scales that divide `pixels` into whole logical pixels: Hyprland
/// refuses any other (and picks one itself, with a warning on screen).
fn even_scales(pixels: (i32, i32)) -> Vec<f64> {
    [1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0]
        .into_iter()
        .filter(|scale| {
            let whole = |side: i32| (f64::from(side) / scale).fract().abs() < 1e-9;
            whole(pixels.0) && whole(pixels.1)
        })
        .collect()
}

/// Sets output `name` to `mode` at `scale`. Placed by Hyprland, right of the others: a place of our own moved the
/// person's screens, which it lays out around the ones with a fixed place. Hyprland with a Lua config has no `keyword`;
/// either way `hyprctl` says "ok" or why not, and exits 0.
fn hyprland_mode(name: &str, mode: &str, scale: f64) -> Result<String, String> {
    let rule = format!("{name},{mode}@60,auto,{scale}");
    if let Ok(said) = run("hyprctl", &["keyword", "monitor", &rule]) {
        if said.trim() == "ok" {
            return Ok(said);
        }
    }
    let rule = format!(
        "hl.monitor({{output=\"{name}\", mode=\"{mode}@60\", position=\"auto\", scale={scale}}})"
    );
    let said = run("hyprctl", &["eval", &rule])?;
    if said.trim() == "ok" {
        Ok(said)
    } else {
        Err(format!("Hyprland refused the new screen: {}", said.trim()))
    }
}

/// Where the made outputs are noted until they are removed, one file each.
fn leftover_dir() -> std::path::PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("desklink/extend-outputs")
}

fn remove(kind: Compositor, name: &str) {
    let _ = std::fs::remove_file(leftover_dir().join(name));
    let result = match kind {
        Compositor::Sway => run("swaymsg", &["output", name, "unplug"]),
        Compositor::Hyprland => run("hyprctl", &["output", "remove", name]),
    };
    if let Err(error) = result {
        eprintln!("[DeskLink] Could not remove the extended display {name}: {error}");
    }
}

impl DesktopSession for WlrExtend {
    fn active(&self) -> PortalStream {
        self.stream
    }
    fn stream_count(&self) -> usize {
        1
    }
    fn next_stream(&self) -> PortalStream {
        self.stream
    }
    fn knows_active_pixels(&self) -> bool {
        true
    }
    fn set_active_pixels(&self, _: (i32, i32)) {}
    fn is_session_closed(&self) -> bool {
        false
    }
    fn pointer_motion(&self, dx: f64, dy: f64) -> Result<(), String> {
        self.input.motion(dx, dy)
    }
    fn pointer_motion_absolute(&self, x: f64, y: f64) -> Result<(), String> {
        self.input
            .motion_absolute(&self.stream, Some(self.position), x, y)
    }
    fn pointer_button(&self, button: i32, pressed: bool) -> Result<(), String> {
        self.input.button(button, pressed)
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
    fn only_scales_giving_whole_pixels_are_used() {
        assert_eq!(even_scales((1080, 2400)), [1.0, 1.25, 1.5, 2.0, 2.5, 3.0]);
        assert_eq!(even_scales((1081, 2401)), [1.0]);
    }

    #[test]
    fn sway_and_hyprland_outputs_are_read_in_logical_units() {
        let sway = serde_json::json!([
            {"name": "eDP-1", "rect": {"x": 0, "y": 0, "width": 1280, "height": 800}},
            {"name": "HEADLESS-1", "rect": {"x": 1280, "y": 0, "width": 540, "height": 1200}}
        ]);
        assert_eq!(
            parse_outputs(Compositor::Sway, &sway)[1],
            Output {
                name: "HEADLESS-1".into(),
                rect: (1280, 0, 540, 1200)
            }
        );
        let hypr = serde_json::json!([
            {"name": "DESKLINK-7", "x": 1920, "y": 0, "width": 1080, "height": 2400, "scale": 2.0}
        ]);
        assert_eq!(
            parse_outputs(Compositor::Hyprland, &hypr)[0].rect,
            (1920, 0, 540, 1200)
        );
        // A monitor turned on its side takes its height of the desktop.
        let turned = serde_json::json!([
            {"name": "DP-1", "x": 0, "y": 0, "width": 1920, "height": 1080, "scale": 1.0, "transform": 1}
        ]);
        assert_eq!(
            parse_outputs(Compositor::Hyprland, &turned)[0].rect,
            (0, 0, 1080, 1920)
        );
    }

    /// One device's live screen is not another's leftover.
    #[test]
    fn only_outputs_of_another_run_are_leftovers() {
        let dir = std::env::temp_dir().join(format!("desklink-outputs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["HEADLESS-1", "HEADLESS-2"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        let mine = HashSet::from(["HEADLESS-2".to_string()]);
        assert_eq!(leftovers(&dir, Some(&mine)), ["HEADLESS-1"]);
        assert_eq!(leftovers(&dir, None).len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(leftovers(&dir, None).is_empty());
    }

    /// A real sway or Hyprland, its one screen 1280 wide: an
    /// output appears at the size asked, and goes with the share.
    #[test]
    #[ignore = "needs a running sway or Hyprland"]
    fn live_output_comes_and_goes() {
        let extend = WlrExtend::start((1080, 2400)).unwrap();
        let name = extend.output_name().to_string();
        let listed = outputs(compositor().unwrap()).unwrap();
        let made = listed.iter().find(|o| o.name == name).unwrap();
        let scale =
            super::super::virtual_display::pick_scale((1080, 2400), &even_scales((1080, 2400)));
        let logical = super::super::virtual_display::logical_size((1080, 2400), scale);
        assert_eq!((made.rect.2, made.rect.3), logical, "scale {scale}");
        assert_eq!(made.rect.0, 1280, "right of the 1280-wide screen");
        // Its frames are read at the device's pixel size.
        use gst::prelude::*;
        gst::init().unwrap();
        let pipeline = gst::Pipeline::new();
        let source =
            super::super::screen::wlr_capture::wlr_output_source(extend.output_name()).unwrap();
        let sink = gst::ElementFactory::make("fakesink").build().unwrap();
        pipeline.add_many([&source, &sink]).unwrap();
        source.link(&sink).unwrap();
        let frames = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = std::sync::Arc::clone(&frames);
        sink.static_pad("sink")
            .unwrap()
            .add_probe(gst::PadProbeType::BUFFER, move |pad, _| {
                if let Some(caps) = pad.current_caps() {
                    let s = caps.structure(0).unwrap();
                    seen.lock().unwrap().push((
                        s.get::<i32>("width").unwrap(),
                        s.get::<i32>("height").unwrap(),
                    ));
                }
                gst::PadProbeReturn::Ok
            });
        pipeline.set_state(gst::State::Playing).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1500));
        pipeline.set_state(gst::State::Null).unwrap();
        let frames = frames.lock().unwrap().clone();
        assert!(
            frames.len() >= 3,
            "frames keep coming on a still screen: {}",
            frames.len()
        );
        assert!(
            frames.iter().all(|size| *size == (1080, 2400)),
            "{frames:?}"
        );
        drop(extend);
        assert!(!outputs(compositor().unwrap())
            .unwrap()
            .iter()
            .any(|o| o.name == name));
    }
}
