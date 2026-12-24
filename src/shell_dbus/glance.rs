//! `derx06.desklink.com.Glance1`: what the tray's tooltip says (each paired phone, its state in words,
//! its battery, the live session line) as one JSON string, for a panel widget or a status bar
//! (`desklink --status-json`). Read-only, no verbs, and nothing the tooltip does not already show:
//! no notifications, calls, media titles, file names or per-phone settings (those stay behind
//! Shell1's Shell-only gate). Exported on every desktop, GNOME too, so the command works there.

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::application::DesklinkApplication;
use crate::device_links::device::DeviceView;

pub(crate) const PATH: &str = "/derx06/desklink/com/Glance";
pub(crate) const INTERFACE: &str = "derx06.desklink.com.Glance1";
pub(crate) const XML: &str = r#"<node>
  <interface name="derx06.desklink.com.Glance1">
    <method name="Devices"><arg name="json" type="s" direction="out"/></method>
  </interface>
</node>"#;

fn live_battery(device: &DeviceView) -> Option<&crate::device_links::device::BatteryStatus> {
    (device.battery_status.as_ref()).filter(|_| device.feature_transport_ready)
}

/// The tooltip's facts as JSON: `{"devices":[{name,words,ready,battery,charging,live}],"summary":…}`.
pub(crate) fn devices_json(devices: &[DeviceView]) -> String {
    let paired: Vec<serde_json::Value> = devices
        .iter()
        .filter(|device| device.trusted)
        .map(|device| {
            serde_json::json!({
                "name": device.name,
                "words": crate::desk_menu::status_words(device),
                "ready": device.feature_transport_ready && !device.quiet,
                // Only a live reading: a stale one would read as current.
                "battery": live_battery(device).map(|b| b.current_charge),
                "charging": live_battery(device).is_some_and(|b| b.is_charging),
                "live": crate::application::session_line(device),
            })
        })
        .collect();
    serde_json::json!({ "devices": paired, "summary": crate::desk_menu::tooltip(devices) })
        .to_string()
}

pub fn export(app: &DesklinkApplication, connection: &gio::DBusConnection) {
    let Some(interface) = gio::DBusNodeInfo::for_xml(XML)
        .ok()
        .and_then(|node| node.lookup_interface(INTERFACE))
    else {
        return;
    };
    let weak = app.downgrade();
    let registered = connection
        .register_object(PATH, &interface)
        .method_call(move |_, _, _, _, _, _, invocation| {
            crate::guard("glance call", (), || {
                let devices = weak
                    .upgrade()
                    .and_then(|app| app.daemon_handle())
                    .map(|daemon| daemon.devices())
                    .unwrap_or_default();
                invocation.return_value(Some(&(devices_json(&devices),).to_variant()));
            })
        })
        .build();
    if let Err(error) = registered {
        eprintln!("[Glance] Could not export {PATH}: {error}");
    }
}

/// `desklink --status-json`: asks the running DeskLink and prints the answer; without one, says so
/// as JSON on stdout and exits 1.
pub fn run_cli() -> glib::ExitCode {
    let reply = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
        .map_err(|error| error.to_string())
        .and_then(|bus| {
            bus.call_sync(
                Some("derx06.desklink.com"),
                PATH,
                INTERFACE,
                "Devices",
                None,
                None,
                gio::DBusCallFlags::NO_AUTO_START,
                2_000,
                gio::Cancellable::NONE,
            )
            .map_err(|error| error.to_string())
        })
        .and_then(|reply| {
            reply
                .try_child_value(0)
                .and_then(|json| json.get::<String>())
                .ok_or_else(|| "unexpected reply".to_string())
        });
    match reply {
        Ok(json) => {
            println!("{json}");
            glib::ExitCode::SUCCESS
        }
        Err(error) => {
            println!(
                "{}",
                serde_json::json!({ "devices": [], "error": format!("DeskLink is not answering: {error}") })
            );
            glib::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glance_carries_the_tooltips_facts_and_nothing_private() {
        let mut phone = crate::desk_menu::test_phone("g1", true);
        phone.name = "Pixel 8".into();
        phone.battery_status = Some(crate::device_links::device::BatteryStatus {
            current_charge: 82,
            is_charging: true,
            battery_quantity: None,
            threshold_event: None,
            charge_time_remaining: None,
        });
        phone.media_status = Some(crate::device_links::device::MediaStatus {
            player: "p".into(),
            player_list: Vec::new(),
            title: "SECRET-TITLE".into(),
            artist: String::new(),
            album: String::new(),
            is_playing: true,
            volume: None,
            position: None,
            length: None,
            can_seek: false,
            controls: Default::default(),
            position_at: None,
            seek_hold: None,
            album_art_url: None,
            album_art: None,
        });
        let json = devices_json(&[phone]);
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        let first = &value["devices"][0];
        assert_eq!(first["name"], "Pixel 8");
        assert_eq!(first["battery"], 82);
        assert_eq!(first["charging"], true);
        assert_eq!(first["words"], "Connected · 82% · charging");
        assert_eq!(first["ready"], true);
        assert!(
            !json.contains("SECRET-TITLE"),
            "media titles are not tooltip facts"
        );
        let mut keys: Vec<_> = first.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(
            keys,
            ["battery", "charging", "live", "name", "ready", "words"]
        );
        let none: serde_json::Value = serde_json::from_str(&devices_json(&[])).unwrap();
        assert_eq!(none["devices"].as_array().map(Vec::len), Some(0));
        assert_eq!(none["summary"], "No device paired");
    }
}
