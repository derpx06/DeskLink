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
    let send = move |value: i64| {
        daemon.send(DaemonCommand::SendMprisSetVolume(
            id.clone(),
            player.clone(),
            value,
        ))
    };
    // At most every 200 ms, and always the value it was left at.
    let send = std::rc::Rc::new(send);
    let pending = std::rc::Rc::new(std::cell::Cell::new(None::<i64>));
    let waiting = std::rc::Rc::new(std::cell::Cell::new(false));
    scale.connect_change_value(move |_, _, value| {
        let value = value.round().clamp(0.0, 100.0) as i64;
        if waiting.replace(true) {
            pending.set(Some(value));
        } else {
            send(value);
            hold_volume(
                std::rc::Rc::clone(&send),
                std::rc::Rc::clone(&pending),
                std::rc::Rc::clone(&waiting),
            );
        }
        gtk::glib::Propagation::Proceed
    });
    scale
}

/// 200 ms after a value went out: the latest one set meanwhile goes, and holds
/// the next back again; with none, the next change goes at once.
fn hold_volume<F: Fn(i64) + 'static>(
    send: std::rc::Rc<F>,
    pending: std::rc::Rc<std::cell::Cell<Option<i64>>>,
    waiting: std::rc::Rc<std::cell::Cell<bool>>,
) {
    let after = std::time::Duration::from_millis(200);
    gtk::glib::timeout_add_local_once(after, move || match pending.take() {
        Some(value) => {
            send(value);
            hold_volume(send, pending, waiting);
        }
        None => waiting.set(false),
    });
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
        Some("Waiting for the device")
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

/// The cover, or a neutral tile with a note glyph when there is none. The pixels were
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
        // The picture is an overlay, which is not measured: a big cover (a
        // wide video thumbnail) is cropped to the box, it never makes the
        // box, or the card around it, as big as itself.
        let frame = gtk::Overlay::builder()
            .child(
                &gtk::Box::builder()
                    .width_request(size)
                    .height_request(size)
                    .build(),
            )
            .build();
        frame.add_overlay(&picture);
        art.append(&frame);
    } else {
        // No cover: the calm neutral tile (`.album-art`), with the music glyph.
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

/// Where the player would be, while the phone is not sharing what plays (its switch is off, which is
/// the default: it needs notification access there): Home says so, with the one-tap "Ask on device".
/// Without it a tablet playing a video showed no player and nothing said why.
pub(super) fn media_off_card(device: &DeviceView) -> Option<gtk::Box> {
    if media_to_show(device).is_some() || !device.feature_transport_ready {
        return None;
    }
    let need = crate::window::requirements::phone_step(
        &crate::window::requirements::PhoneFacts::from_device(device),
        "media",
    )?;
    let card = gtk::Box::builder()
        .spacing(14)
        .css_classes(["home-np"])
        .build();
    card.set_widget_name("home-w-media-off");
    card.append(
        &gtk::Image::builder()
            .icon_name("desklink-music-note-symbolic")
            .pixel_size(24)
            .accessible_role(gtk::AccessibleRole::Presentation)
            .build(),
    );
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .build();
    words.append(&ellipsized(
        &format!("See what's playing on {}", device.name),
        &["home-np-title"],
    ));
    words.append(&ellipsized(&need.title, &["home-q-hint"]));
    card.append(&words);
    if let Some(label) = need.fix.label() {
        let ask = button(ButtonKind::Tonal, label, None);
        ask.set_valign(gtk::Align::Center);
        ask.connect_clicked(move |button| crate::window::requirements::run(button, &need));
        card.append(&ask);
    }
    Some(card)
}

/// The Now playing card (canvas): the cover (square), the track and who
/// plays it, the timeline with both times, and previous, play and next. A
/// click on the title opens the player window. `None` while the phone
/// reports no media.
pub(super) fn now_playing_card(daemon: &DaemonHandle, device: &DeviceView) -> Option<gtk::Box> {
    let media = media_to_show(device)?;
    let card = gtk::Box::builder()
        .spacing(14)
        .css_classes(["home-np"])
        .build();
    card.set_widget_name("home-w-media");
    // The cover's own colour washes the card, and the timeline takes it.
    if let Some(colour) = media
        .album_art
        .as_ref()
        .and_then(super::media_tint::dominant)
    {
        let dark = adw::StyleManager::default().is_dark();
        super::media_tint::tint(
            &card,
            &super::media_tint::css(super::media_tint::for_theme(colour, dark)),
        );
    }
    // Cover and names stay together when the card stacks (`studio::relayout`).
    let head_row = gtk::Box::builder().spacing(14).build();
    head_row.append(&art(44, media.album_art.as_ref()));
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .valign(gtk::Align::Center)
        .width_request(190)
        .build();
    let title = ellipsized(&track_title(media), &["home-np-title"]);
    title.set_xalign(0.0);
    let open = gtk::Button::builder()
        .child(&title)
        .css_classes(["flat", "home-np-open"])
        .tooltip_text("Open Now playing")
        .halign(gtk::Align::Start)
        .build();
    open.update_property(&[gtk::accessible::Property::Label("Open Now playing")]);
    {
        let (daemon, id) = (daemon.clone(), device.id.clone());
        // Debug builds: a made-up device is not the daemon's, show it as it is.
        #[cfg(debug_assertions)]
        let made_up = id.starts_with("fake").then(|| device.clone());
        open.connect_clicked(move |button| {
            let found = daemon.devices().into_iter().find(|d| d.id == id);
            #[cfg(debug_assertions)]
            let found = found.or_else(|| made_up.clone());
            if let Some(device) = found {
                super::player::open_window(button, &daemon, &device);
            }
        });
    }
    // The title, and sound bars beside it that move while it plays.
    let head = gtk::Box::builder().spacing(10).build();
    head.append(&open);
    head.append(&super::media_tint::equaliser(media.is_playing));
    words.append(&head);
    words.append(&ellipsized(
        &track_source(media, &device.name),
        &["dl-secondary", "caption"],
    ));
    head_row.append(&words);
    card.append(&head_row);
    let line = gtk::Box::builder()
        .spacing(10)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    if let Some(length) = media.length.filter(|length| *length > 0) {
        let at = shown_position(media, std::time::Instant::now());
        let pos = text(&clock(at), &["home-when"]);
        pos.set_widget_name(&format!("media-pos:{}", device.id));
        let scale = seek_scale(daemon, device, media, &pos, at, length);
        scale.add_css_class("home-seek");
        let left = text(&format!("-{}", clock(length - at)), &["home-when"]);
        left.set_widget_name(&format!("media-left:{}", device.id));
        line.append(&pos);
        line.append(&scale);
        line.append(&left);
    }
    card.append(&line);
    card.append(&media_controls(
        daemon,
        device,
        &media.player,
        media.is_playing,
    ));
    Some(card)
}
