//! The device as a second display on sway and Hyprland (F2 Extend), whose
//! portal cannot add a monitor. The compositor makes a headless output of
//! the device's size (`swaymsg create_output`, `hyprctl output create
//! headless`), placed right of the others and scaled like GNOME's (see
//! `virtual_display::pick_scale`); its frames are read with wlr-screencopy
//! (`screen::wlr_capture`) and input goes through the virtual pointer and
//! keyboard (`wlr_input`). The output is removed when the share ends, and
//! by name at the next start if DeskLink died first.
//!
//! Neither compositor asks anybody, so only a device approved at this desk
//! (Remote Control → Approve…) may extend it.

use std::process::Command;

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
                // Hyprland gives pixels and the scale.
                Compositor::Hyprland => {
                    let scale = int(entry, "scale").max(1.0);
                    (
                        int(entry, "x"),
                        int(entry, "y"),
                        int(entry, "width") / scale,
                        int(entry, "height") / scale,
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
    kind: Compositor,
    name: String,
    stream: PortalStream,
    position: (i32, i32),
    input: WlrInput,
}

impl WlrExtend {
    /// Makes an output of `pixels` right of the others.
    pub(crate) fn start(pixels: (i32, i32)) -> Result<Self, String> {
        let kind = compositor().ok_or("This desktop cannot add a screen for the device")?;
        // A leftover of a DeskLink that died mid-share.
        if let Ok(old) = std::fs::read_to_string(leftover_file()) {
            let old = old.trim();
            if !old.is_empty() && outputs(kind)?.iter().any(|o| o.name == old) {
                remove(kind, old);
            }
        }
        let before = outputs(kind)?;
        let right = before
            .iter()
            .map(|o| o.rect.0 + o.rect.2)
            .max()
            .unwrap_or(0);
        let scale = super::virtual_display::pick_scale(pixels, &even_scales(pixels));
        let mode = format!("{}x{}", pixels.0, pixels.1);
        let name = match kind {
            Compositor::Sway => {
                run("swaymsg", &["create_output"])?;
                let made = outputs(kind)?
                    .into_iter()
                    .find(|o| !before.iter().any(|b| b.name == o.name))
                    .ok_or("sway made no new output")?
                    .name;
                run(
                    "swaymsg",
                    &[
                        "--",
                        "output",
                        &made,
                        "mode",
                        "--custom",
                        &format!("{mode}@60Hz"),
                        "scale",
                        &scale.to_string(),
                        "position",
                        &right.to_string(),
                        "0",
                    ],
                )
                .inspect_err(|_| remove(kind, &made))?;
                made
            }
            Compositor::Hyprland => {
                let name = format!("{PREFIX}{}", std::process::id());
                run("hyprctl", &["output", "create", "headless", &name])?;
                run(
                    "hyprctl",
                    &[
                        "keyword",
                        "monitor",
                        &format!("{name},{mode}@60,{right}x0,{scale}"),
                    ],
                )
                .inspect_err(|_| remove(kind, &name))?;
                name
            }
        };
        let _ = std::fs::create_dir_all(
            leftover_file()
                .parent()
                .unwrap_or(std::path::Path::new(".")),
        );
        let _ = std::fs::write(leftover_file(), &name);
        let made = outputs(kind)?
            .into_iter()
            .find(|o| o.name == name)
            .ok_or("The new screen is gone")?;
        let input = match WlrInput::connect() {
            Ok(input) => input,
            Err(error) => {
                remove(kind, &name);
                return Err(error);
            }
        };
        Ok(Self {
            kind,
            stream: PortalStream {
                node_id: 1,
                width: made.rect.2.max(1),
                height: made.rect.3.max(1),
                pipewire_serial: None,
            },
            position: (made.rect.0, made.rect.1),
            name,
            input,
        })
    }

    pub(crate) fn output_name(&self) -> &str {
        &self.name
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

/// Where the made output's name is kept until it is removed.
fn leftover_file() -> std::path::PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("desklink/extend-output")
}

fn remove(kind: Compositor, name: &str) {
    if std::fs::read_to_string(leftover_file()).is_ok_and(|kept| kept.trim() == name) {
        let _ = std::fs::remove_file(leftover_file());
    }
    let result = match kind {
        Compositor::Sway => run("swaymsg", &["output", name, "unplug"]),
        Compositor::Hyprland => run("hyprctl", &["output", "remove", name]),
    };
    if let Err(error) = result {
        eprintln!("[DeskLink] Could not remove the extended display {name}: {error}");
    }
}

impl Drop for WlrExtend {
    fn drop(&mut self) {
        remove(self.kind, &self.name);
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
    }

    /// A real sway (`SWAYSOCK`, `WAYLAND_DISPLAY` as an absolute path): an
    /// output appears at the size asked, and goes with the share.
    #[test]
    #[ignore = "needs a running sway"]
    fn live_sway_output_comes_and_goes() {
        let extend = WlrExtend::start((1080, 2400)).unwrap();
        let name = extend.output_name().to_string();
        let listed = outputs(Compositor::Sway).unwrap();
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
        assert!(!outputs(Compositor::Sway)
            .unwrap()
            .iter()
            .any(|o| o.name == name));
    }
}
