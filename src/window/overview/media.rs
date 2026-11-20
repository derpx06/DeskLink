//! The device card's now-playing panel: position, seek, controls, volume and the cover art.
//!
//! Sibling edges: none. Outside: `media_art`, `media_seek`.

use super::*;

/// The media the device card shows: only while the link is live (what the
/// phone last said is stale otherwise), and paused too (hiding it on Pause
/// left no button to play again); not an empty player.
pub(super) fn media_to_show(
    device: &DeviceView,
) -> Option<&crate::device_links::device::MediaStatus> {
    if !device.feature_transport_ready {
        return None;
    }
    device
        .media_status
        .as_ref()
        .filter(|media| media.is_playing || !media.title.is_empty())
}

/// The phone's music, as the strip inside the device card: the cover (a
/// tinted tile when the phone sent none), the title, "artist · app", the
/// controls, and under them the timeline with both times when the length is
/// known. The player's volume sits in a small popover.
pub(super) fn now_playing_panel(
    daemon: &DaemonHandle,
    device: &DeviceView,
    stacked: bool,
) -> Option<gtk::Box> {
    let media = media_to_show(device)?;
    let panel = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .css_classes(["dl-now-playing", "now-playing"])
        .build();
    panel.set_widget_name("now-playing");
    let top = gtk::Box::builder().spacing(12).build();
    // The cover and the words are the strip's face: a click on them opens the
    // player (`player`), as its chevron does.
    let head = gtk::Box::builder()
        .spacing(12)
        .hexpand(true)
        .css_classes(["dl-np-head"])
        .build();
    head.append(&art(56, media.album_art.as_ref()));
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(1)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    let title = ellipsized(&track_title(media), &["dl-np-title"]);
    title.set_width_chars(8);
    words.append(&title);
    let source = ellipsized(
        &track_source(media, &device.name),
        &["dl-secondary", "caption"],
    );
    source.set_width_chars(8);
    words.append(&source);
    head.append(&words);
    top.append(&head);
    // Narrow (the preview above the words): the title and the artist get the
    // whole line, the controls their own row under it.
    let keys = if stacked {
        gtk::Box::builder()
            .spacing(4)
            .halign(gtk::Align::Center)
            .build()
    } else {
        top.clone()
    };
    let controls = media_controls(daemon, device, &media.player, media.is_playing);
    keys.append(&controls);
    if let Some(volume) = media.volume {
        keys.append(&volume_button(daemon, device, &media.player, volume));
    }
    top.append(&super::player::expand_button(&panel, &head, daemon, device));
    panel.append(&top);
    if stacked {
        panel.append(&keys);
    }
    if let Some(length) = media.length.filter(|l| *l > 0) {
        let progress = gtk::Box::builder().spacing(10).build();
        let at = shown_position(media, std::time::Instant::now());
        let pos = text(&clock(at), &["dl-mono", "caption", "dl-secondary"]);
        pos.set_widget_name(&format!("media-pos:{}", device.id));
        progress.append(&pos);
        progress.append(&seek_scale(daemon, device, media, &pos, at, length));
        progress.append(&text(
            &clock(length),
            &["dl-mono", "caption", "dl-secondary"],
        ));
        panel.append(&progress);
    }
    Some(panel)
}

/// The track's title; "Playing" when the player gave none.
pub(super) fn track_title(media: &crate::device_links::device::MediaStatus) -> String {
    if media.title.is_empty() {
        "Playing".to_string()
    } else {
        media.title.clone()
    }
}

/// "Arijit Singh · Spotify": the artist and the app it plays in (the phone's
/// name when the player has none); only the app when there is no artist.
pub(super) fn track_source(
    media: &crate::device_links::device::MediaStatus,
    phone: &str,
) -> String {
    let app = if media.player.is_empty() {
        phone
    } else {
        &media.player
    };
    if media.artist.is_empty() {
        app.to_string()
    } else {
        format!("{} · {app}", media.artist)
    }
}

/// The volume: a speaker button with the slider in its popover (a strip
/// has no room for a slider beside the controls).
/// The volume slider: sends at most five values a second.
pub(super) fn volume_scale(
    daemon: &DaemonHandle,
    device: &DeviceView,
    player: &str,
    volume: i64,
) -> gtk::Scale {
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
    scale.set_draw_value(false);
    scale.set_width_request(140);
    scale.set_value(volume.clamp(0, 100) as f64);
    scale.add_css_class("track");
    scale.update_property(&[gtk::accessible::Property::Label("Volume")]);
    scale.set_sensitive(
        can_send_feature(device, PACKET_TYPE_MPRIS_REQUEST) && device.feature_transport_ready,
    );
    let (daemon, id, player) = (daemon.clone(), device.id.clone(), player.to_string());
    let last = std::cell::Cell::new(std::time::Instant::now() - std::time::Duration::from_secs(1));
    scale.connect_change_value(move |_, _, value| {
        let now = std::time::Instant::now();
        if now.duration_since(last.get()) >= std::time::Duration::from_millis(200) {
            last.set(now);
            daemon.send(DaemonCommand::SendMprisSetVolume(
                id.clone(),
                player.clone(),
                value.round() as i64,
            ));
        }
        gtk::glib::Propagation::Proceed
    });
    scale
}

fn volume_button(
    daemon: &DaemonHandle,
    device: &DeviceView,
    player: &str,
    volume: i64,
) -> gtk::MenuButton {
    let scale = volume_scale(daemon, device, player, volume);
    let popover = gtk::Popover::builder().child(&scale).build();
    popover.add_css_class("dl-popover");
    let button = gtk::MenuButton::builder()
        .icon_name("desklink-volume-up-symbolic")
        .tooltip_text("Volume")
        .valign(gtk::Align::Center)
        .popover(&popover)
        .css_classes(["circular", "flat"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label("Volume")]);
    button
}

/// "1:12", "12:05", "1:02:03" for an hour or more.
pub(super) fn clock(ms: i64) -> String {
    let secs = ms.max(0) / 1000;
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}

/// Where the phone's track is now: the last report, moved on while it plays.
pub(super) fn shown_position(
    media: &crate::device_links::device::MediaStatus,
    now: std::time::Instant,
) -> i64 {
    let position = media.position.unwrap_or(0);
    match media.position_at {
        Some(at) => crate::device_links::media_seek::now_at(
            position,
            at,
            now,
            media.is_playing,
            media.length,
        ),
        None => position,
    }
}

/// The track's timeline: drag or click to seek the phone's player. Values go
/// out at most five a second while dragging and always on release; the bar
/// is dimmed, with the reason as its tooltip, when the player cannot seek.
pub(super) fn seek_scale(
    daemon: &DaemonHandle,
    device: &DeviceView,
    media: &crate::device_links::device::MediaStatus,
    pos: &gtk::Label,
    at: i64,
    length: i64,
) -> gtk::Scale {
    use crate::device_links::media_seek::{blocked, Throttle, DRAG_EVERY};
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };
    let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, length as f64, 1000.0);
    scale.set_draw_value(false);
    scale.set_hexpand(true);
    scale.set_valign(gtk::Align::Center);
    scale.set_value(at as f64);
    scale.add_css_class("track");
    scale.set_widget_name(&format!("media-seek:{}", device.id));
    scale.update_property(&[gtk::accessible::Property::Label("Track position")]);
    let linked =
        can_send_feature(device, PACKET_TYPE_MPRIS_REQUEST) && device.feature_transport_ready;
    let reason = blocked(media.can_seek, media.length).or(if linked {
        None
    } else {
        Some("Waiting for the phone")
    });
    scale.set_sensitive(reason.is_none());
    scale.set_tooltip_text(reason);
    let state = Rc::new(RefCell::new((Throttle::default(), None::<i64>)));
    let scheduled = Rc::new(Cell::new(false));
    let send = {
        let (daemon, id, player) = (daemon.clone(), device.id.clone(), media.player.clone());
        Rc::new(move |ms: i64| {
            daemon.send(DaemonCommand::SendMprisSetPosition(
                id.clone(),
                player.clone(),
                ms,
            ))
        })
    };
    {
        let (state, scheduled, send, pos) =
            (state.clone(), scheduled.clone(), send.clone(), pos.clone());
        scale.connect_change_value(move |_, _, value| {
            let ms = (value.round() as i64).clamp(0, length);
            pos.set_label(&clock(ms));
            let due = {
                let mut state = state.borrow_mut();
                state.1 = Some(ms);
                state.0.due(std::time::Instant::now())
            };
            if due {
                state.borrow_mut().1 = None;
                send(ms);
            } else if !scheduled.replace(true) {
                let (state, scheduled, send) = (state.clone(), scheduled.clone(), send.clone());
                gtk::glib::timeout_add_local_once(DRAG_EVERY, move || {
                    scheduled.set(false);
                    let pending = state.borrow_mut().1.take();
                    if let Some(ms) = pending {
                        state.borrow_mut().0.force(std::time::Instant::now());
                        send(ms);
                    }
                });
            }
            gtk::glib::Propagation::Proceed
        });
    }
    // The window leaves the bar alone while it is held (the page is redrawn
    // with the phone's position as the finger moves otherwise).
    let click = gtk::GestureClick::new();
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let scale = scale.clone();
        click.connect_pressed(move |_, _, _, _| scale.add_css_class("seeking"));
    }
    {
        let (scale, state, send) = (scale.clone(), state.clone(), send.clone());
        click.connect_released(move |_, _, _, _| {
            scale.remove_css_class("seeking");
            let pending = state.borrow_mut().1.take();
            if let Some(ms) = pending {
                state.borrow_mut().0.force(std::time::Instant::now());
                send(ms);
            }
        });
    }
    scale.add_controller(click);
    scale
}

/// Previous, play/pause and next for the phone's player.
pub(super) fn media_controls(
    daemon: &DaemonHandle,
    device: &DeviceView,
    player: &str,
    playing: bool,
) -> gtk::Box {
    let controls = gtk::Box::builder()
        .spacing(4)
        .valign(gtk::Align::Center)
        .build();
    // Previous, play, next keep their order in a right-to-left language.
    controls.set_direction(gtk::TextDirection::Ltr);
    let can = can_send_feature(device, PACKET_TYPE_MPRIS_REQUEST) && device.feature_transport_ready;
    for (icon, label, action, class) in [
        (
            "desklink-skip-previous-symbolic",
            "Previous",
            "Previous",
            "flat",
        ),
        (
            if playing {
                "desklink-pause-symbolic"
            } else {
                "desklink-play-arrow-symbolic"
            },
            if playing { "Pause" } else { "Play" },
            "PlayPause",
            "play-button",
        ),
        ("desklink-skip-next-symbolic", "Next", "Next", "flat"),
    ] {
        let button = gtk::Button::builder()
            .icon_name(icon)
            .tooltip_text(label)
            .valign(gtk::Align::Center)
            .sensitive(can)
            .css_classes(["circular", class])
            .build();
        button.update_property(&[gtk::accessible::Property::Label(label)]);
        let (daemon, id, player) = (daemon.clone(), device.id.clone(), player.to_string());
        button.connect_clicked(move |_| {
            daemon.send(DaemonCommand::SendMprisAction(
                id.clone(),
                player.clone(),
                action.to_string(),
            ))
        });
        controls.append(&button);
    }
    controls
}

/// Album art stand-in: a soft gradient tile (the phone sends no artwork).
/// The cover, or the gradient square when there is none. The pixels were
/// decoded on the daemon thread; wrapping them is a copy-free texture.
pub(super) fn art(size: i32, cover: Option<&crate::device_links::media_art::PhoneArt>) -> gtk::Box {
    let art = gtk::Box::builder()
        .width_request(size)
        .height_request(size)
        .valign(gtk::Align::Center)
        .css_classes(["album-art"])
        .accessible_role(gtk::AccessibleRole::Presentation)
        .overflow(gtk::Overflow::Hidden)
        .build();
    art.set_hexpand(false);
    if let Some(cover) = cover {
        let format = if cover.has_alpha {
            gtk::gdk::MemoryFormat::R8g8b8a8
        } else {
            gtk::gdk::MemoryFormat::R8g8b8
        };
        let texture = gtk::gdk::MemoryTexture::new(
            cover.width,
            cover.height,
            format,
            &cover.pixels,
            cover.stride,
        );
        let picture = gtk::Picture::builder()
            .paintable(&texture)
            .content_fit(gtk::ContentFit::Cover)
            .hexpand(true)
            .vexpand(true)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build();
        art.append(&picture);
    } else {
        // No cover: the tint, with the music glyph.
        art.add_css_class("dl-tint-pink");
        art.append(
            &gtk::Image::builder()
                .icon_name("desklink-music-note-symbolic")
                .hexpand(true)
                .accessible_role(gtk::AccessibleRole::Presentation)
                .build(),
        );
    }
    art
}
