//! The expanded player: its own window, independent of the main one (like the
//! device screen window). The strip's chevron, or a click on its cover and
//! words, opens it; Esc or its close button closes it, and it closes by itself
//! when nothing plays any more. It follows the track, the play state and the
//! position on its own, so the main window can be closed or busy.
//!
//! The phone's media data has no shuffle or repeat state, so there are no
//! such buttons. The seek bar and times carry the strip's names
//! (`media-seek:`, `media-pos:`), so the page's in-place refresh moves both.
//!
//! Sibling edges: `media` (the strip, its controls, seek and volume).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::media::{art, clock, media_controls, media_to_show, seek_scale, shown_position};
use super::media::{track_source, track_title, volume_scale};
use super::*;

/// The strip's chevron. It also wires the strip's face (`head`) to open the
/// player on a click; the chevron is the keyboard's way in (Enter, Space).
pub(super) fn expand_button(
    panel: &gtk::Box,
    head: &gtk::Box,
    daemon: &DaemonHandle,
    device: &DeviceView,
) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name("desklink-expand-less-symbolic")
        .tooltip_text("Open player")
        .valign(gtk::Align::Center)
        .css_classes(["circular", "flat", "dl-np-expand"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label("Open player")]);
    button.set_widget_name("np-expand");
    let open: Rc<dyn Fn()> = {
        // The track as the page was built with it (the page is built again
        // when the track, the state or the link changes; the time moves on).
        let (panel, daemon, device) = (panel.downgrade(), daemon.clone(), device.clone());
        Rc::new(move || {
            let Some(panel) = panel.upgrade() else {
                return;
            };
            open_window(&panel, &daemon, &device);
        })
    };
    {
        let open = open.clone();
        button.connect_clicked(move |_| open());
    }
    head.set_cursor_from_name(Some("pointer"));
    let click = gtk::GestureClick::new();
    click.connect_released(move |gesture, _, _, _| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        open();
    });
    head.add_controller(click);
    button
}

thread_local! {
    /// The one player window (a second click raises it).
    static WINDOW: RefCell<Option<gtk::glib::WeakRef<adw::Window>>> = const { RefCell::new(None) };
}

/// The player's identity for "did the track change": a rebuilt body only then, so a seek in
/// progress is never interrupted.
fn track_key(device: &DeviceView) -> Option<(String, String, bool)> {
    media_to_show(device).map(|m| (m.player.clone(), track_title(m), m.is_playing))
}

/// Opens the player window for `device` (or raises it).
fn open_window(anchor: &gtk::Box, daemon: &DaemonHandle, device: &DeviceView) {
    if let Some(existing) = WINDOW.with(|slot| slot.borrow().as_ref().and_then(|w| w.upgrade())) {
        existing.present();
        return;
    }
    let Some(body) = build(daemon, device) else {
        return;
    };
    let holder = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .vexpand(true)
        .build();
    holder.append(&body);
    let header = adw::HeaderBar::builder()
        .css_classes(["flat"])
        .title_widget(&adw::WindowTitle::new(
            "Now playing",
            &format!("ON {}", device.name.to_uppercase()),
        ))
        .build();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&holder));
    let window = adw::Window::builder()
        .title("Now playing")
        .default_width(480)
        .default_height(740)
        .content(&toolbar)
        .css_classes(["dl-player-window"])
        .build();
    if let Some(app) = anchor
        .root()
        .and_downcast::<gtk::Window>()
        .and_then(|main| main.application())
    {
        window.set_application(Some(&app));
    }
    let keys = gtk::EventControllerKey::new();
    {
        let window = window.downgrade();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk::gdk::Key::Escape {
                if let Some(window) = window.upgrade() {
                    window.close();
                }
                return gtk::glib::Propagation::Stop;
            }
            gtk::glib::Propagation::Proceed
        });
    }
    window.add_controller(keys);
    // Follows the phone: a new track or state rebuilds the body; otherwise only the time moves
    // (never while the seek bar is under a finger); nothing playing closes the window.
    {
        let (window, holder, daemon, id) = (
            window.downgrade(),
            holder.downgrade(),
            daemon.clone(),
            device.id.clone(),
        );
        let last = RefCell::new(track_key(device));
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(500), move || {
            let (Some(window), Some(holder)) = (window.upgrade(), holder.upgrade()) else {
                return gtk::glib::ControlFlow::Break;
            };
            let Some(view) = daemon.devices().into_iter().find(|d| d.id == id) else {
                // A made-up device (the debug verbs) is not the daemon's.
                #[cfg(debug_assertions)]
                if id.starts_with("fake") {
                    return gtk::glib::ControlFlow::Continue;
                }
                window.close();
                return gtk::glib::ControlFlow::Break;
            };
            let key = track_key(&view);
            if key.is_none() {
                window.close();
                return gtk::glib::ControlFlow::Break;
            }
            if *last.borrow() != key {
                if let (Some(old), Some(new)) = (holder.first_child(), build(&daemon, &view)) {
                    holder.remove(&old);
                    holder.append(&new);
                }
                *last.borrow_mut() = key;
            } else if let Some(media) = view.media_status.as_ref() {
                let at = shown_position(media, std::time::Instant::now());
                for scale in named_widgets(holder.upcast_ref(), "media-seek:") {
                    if let Some(scale) = scale
                        .downcast_ref::<gtk::Scale>()
                        .filter(|scale| !scale.has_css_class("seeking"))
                    {
                        if (scale.value() - at as f64).abs() > 500.0 {
                            scale.set_value(at as f64);
                        }
                    }
                }
                for label in named_widgets(holder.upcast_ref(), &format!("media-pos:{id}")) {
                    if let Some(label) = label.downcast_ref::<gtk::Label>() {
                        label.set_label(&clock(at));
                    }
                }
                for label in named_widgets(holder.upcast_ref(), &format!("media-left:{id}")) {
                    if let (Some(label), Some(length)) =
                        (label.downcast_ref::<gtk::Label>(), media.length)
                    {
                        label.set_label(&format!("-{}", clock(length - at)));
                    }
                }
            }
            gtk::glib::ControlFlow::Continue
        });
    }
    WINDOW.with(|slot| *slot.borrow_mut() = Some(window.downgrade()));
    window.present();
}

/// The player body for `device`'s current track; `None` when nothing shows.
pub(super) fn build(daemon: &DaemonHandle, device: &DeviceView) -> Option<gtk::Box> {
    let media = media_to_show(device)?;
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(20)
        .width_request(360)
        .vexpand(true)
        .css_classes(["dl-player"])
        .build();
    body.set_widget_name("player");

    let cover = art(330, media.album_art.as_ref());
    cover.add_css_class("dl-art-big");
    cover.set_halign(gtk::Align::Center);
    // The three bars of the board, moving while it plays.
    let stage = gtk::Overlay::builder()
        .child(&cover)
        .halign(gtk::Align::Center)
        .build();
    if media.is_playing {
        stage.add_overlay(&equaliser());
    }
    body.append(&stage);

    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .build();
    // The last word in italic and the accent (theme and accent follow).
    let full = track_title(media);
    let title = ellipsized(&full, &["dl-player-title", "dl-serif"]);
    crate::window::ui_kit::set_serif_title(&title, &full);
    title.set_xalign(0.5);
    title.set_justify(gtk::Justification::Center);
    title.set_tooltip_text(Some(&track_title(media)));
    title.set_widget_name("player-title");
    words.append(&title);
    let source = track_source(media, &device.name);
    let artist = ellipsized(&source, &["dl-secondary"]);
    artist.set_xalign(0.5);
    artist.set_tooltip_text(Some(&source));
    words.append(&artist);
    body.append(&words);

    if let Some(length) = media.length.filter(|l| *l > 0) {
        let at = shown_position(media, std::time::Instant::now());
        let line = gtk::Box::builder().spacing(10).build();
        let pos = text(&clock(at), &["dl-mono", "caption", "dl-secondary"]);
        pos.set_widget_name(&format!("media-pos:{}", device.id));
        let left = text(
            &format!("-{}", clock(length - at)),
            &["dl-mono", "caption", "dl-secondary"],
        );
        left.set_widget_name(&format!("media-left:{}", device.id));
        line.append(&pos);
        line.append(&seek_scale(daemon, device, media, &pos, at, length));
        line.append(&left);
        body.append(&line);
    }

    let controls = media_controls(daemon, device, &media.player, media.is_playing);
    controls.add_css_class("dl-big");
    controls.set_halign(gtk::Align::Center);
    controls.set_spacing(12);
    body.append(&controls);

    if let Some(volume) = media.volume {
        let line = gtk::Box::builder().spacing(8).build();
        let scale = volume_scale(daemon, device, &media.player, volume);
        scale.set_hexpand(true);
        scale.set_width_request(-1);
        let mute = gtk::Button::builder()
            .icon_name(if volume == 0 {
                "desklink-volume-mute-symbolic"
            } else {
                "desklink-volume-up-symbolic"
            })
            .tooltip_text("Mute")
            .css_classes(["circular", "flat"])
            .build();
        mute.update_property(&[gtk::accessible::Property::Label("Mute")]);
        mute.set_sensitive(scale.is_sensitive());
        let before = Rc::new(Cell::new(if volume > 0 { volume } else { 50 }));
        {
            let (scale, daemon, id, player) = (
                scale.clone(),
                daemon.clone(),
                device.id.clone(),
                media.player.clone(),
            );
            mute.connect_clicked(move |button| {
                let now = scale.value().round() as i64;
                let target = if now > 0 {
                    before.set(now);
                    0
                } else {
                    before.get()
                };
                scale.set_value(target as f64);
                button.set_icon_name(if target == 0 {
                    "desklink-volume-mute-symbolic"
                } else {
                    "desklink-volume-up-symbolic"
                });
                daemon.send(DaemonCommand::SendMprisSetVolume(
                    id.clone(),
                    player.clone(),
                    target,
                ));
            });
        }
        line.append(&mute);
        line.append(&scale);
        body.append(&line);
    }

    Some(body)
}

/// Three white bars on the cover's corner that rise and fall with the clock.
fn equaliser() -> gtk::DrawingArea {
    let bars = gtk::DrawingArea::builder()
        .content_width(18)
        .content_height(20)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::End)
        .margin_start(14)
        .margin_bottom(14)
        .can_target(false)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    bars.set_draw_func(|area, cr, _, height| {
        let c = area.color();
        cr.set_source_rgba(
            f64::from(c.red()),
            f64::from(c.green()),
            f64::from(c.blue()),
            f64::from(c.alpha()),
        );
        let now = gtk::glib::monotonic_time() as f64 / 1_000_000.0;
        for (index, period) in [0.9f64, 0.7, 1.1].into_iter().enumerate() {
            let wave = ((now / period) * std::f64::consts::TAU).sin() * 0.5 + 0.5;
            let h = 6.0 + 12.0 * wave;
            cr.rectangle(index as f64 * 7.0, f64::from(height) - h, 4.0, h);
        }
        let _ = cr.fill();
    });
    bars.add_tick_callback(|bars, _| {
        bars.queue_draw();
        gtk::glib::ControlFlow::Continue
    });
    bars
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_links::device::MediaStatus;

    fn playing(title: &str, is_playing: bool, ready: bool) -> DeviceView {
        let info =
            crate::device_links::device_info::DeviceInfo::local("p".into(), "Pixel 9".into());
        let mut device = DeviceView::from_info(&info, "10.0.0.2".into(), true);
        device.feature_transport_ready = ready;
        device.media_status = Some(MediaStatus {
            player: "Spotify".into(),
            title: title.into(),
            artist: "Arijit Singh".into(),
            is_playing,
            volume: Some(40),
            length: Some(281_000),
            position: Some(72_000),
            can_seek: true,
            player_list: Vec::new(),
            album: String::new(),
            position_at: None,
            seek_hold: None,
            album_art_url: None,
            album_art: None,
        });
        device
    }

    /// The player opens exactly when the strip shows: playing or paused with a
    /// title, on a live link; not an empty player, not a link that is down.
    #[test]
    fn the_player_opens_only_while_the_strip_shows() {
        assert!(media_to_show(&playing("Kesariya", true, true)).is_some());
        assert!(
            media_to_show(&playing("Kesariya", false, true)).is_some(),
            "paused too"
        );
        assert!(
            media_to_show(&playing("", false, true)).is_none(),
            "an empty player"
        );
        assert!(
            media_to_show(&playing("Kesariya", true, false)).is_none(),
            "link down"
        );
    }

    /// The expanded player names the track, the phone, every control, and
    /// carries the strip's seek names; it has no shuffle or repeat. (Needs a
    /// display.)
    #[test]
    fn the_expanded_player_has_named_controls_and_no_shuffle() {
        crate::test_display::run(|| {
            let (daemon, _commands) = crate::device_links::daemon::DaemonHandle::detached();
            let device = playing(
                "A very long track title that has to be cut somewhere",
                true,
                true,
            );
            let root: gtk::Widget = build(&daemon, &device).expect("a player").upcast();
            let labels: Vec<String> = named_widgets(&root, "")
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Label>().ok())
                .map(|l| l.label().to_string())
                .collect();
            assert!(labels.iter().any(|l| l.starts_with("A very long")));
            assert!(labels.contains(&"1:12".to_string()));
            assert!(labels.contains(&"-3:29".to_string()));
            let tips: Vec<String> = named_widgets(&root, "")
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .filter_map(|b| b.tooltip_text().map(|t| t.to_string()))
                .collect();
            for name in ["Previous", "Pause", "Next", "Mute"] {
                assert!(tips.contains(&name.to_string()), "{name} in {tips:?}");
            }
            assert!(!tips
                .iter()
                .any(|t| t.contains("huffle") || t.contains("epeat")));
            assert_eq!(named_widgets(&root, "media-seek:").len(), 1);
            assert!(build(&daemon, &playing("", false, true)).is_none());
        });
    }

    /// The strip has its chevron, named for the keyboard and a screen reader.
    #[test]
    fn the_strip_has_an_open_player_button() {
        crate::test_display::run(|| {
            let (daemon, _commands) = crate::device_links::daemon::DaemonHandle::detached();
            let device = playing("Kesariya", true, true);
            let panel = now_playing_panel(&daemon, &device, false).expect("the strip");
            let tips: Vec<String> = named_widgets(panel.upcast_ref(), "")
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .filter_map(|b| b.tooltip_text().map(|t| t.to_string()))
                .collect();
            assert!(tips.contains(&"Open player".to_string()), "{tips:?}");
        });
    }
}
