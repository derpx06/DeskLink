//! Joining a Wi-Fi network through NetworkManager.

use std::collections::HashMap;

use gtk::gio;
use gtk::glib::{self, prelude::ToVariant};

use crate::device_links::webrtc::capture::Wifi;

/// A new connection on the first Wi-Fi device.
pub(crate) fn join(network: &Wifi) -> Result<(), String> {
    let bus = gio::bus_get_sync(gio::BusType::System, None::<&gio::Cancellable>)
        .map_err(|error| format!("No system bus: {error}"))?;
    let call = |path: &str, interface: &str, method: &str, args: Option<glib::Variant>| {
        bus.call_sync(
            Some("org.freedesktop.NetworkManager"),
            path,
            interface,
            method,
            args.as_ref(),
            None,
            gio::DBusCallFlags::NONE,
            10_000,
            None::<&gio::Cancellable>,
        )
        .map_err(|error| format!("NetworkManager: {error}"))
    };
    let devices = call(
        "/org/freedesktop/NetworkManager",
        "org.freedesktop.NetworkManager",
        "GetDevices",
        None,
    )?
    .child_value(0);
    let wifi_device = (0..devices.n_children())
        .filter_map(|index| devices.child_value(index).str().map(str::to_string))
        .find(|path| {
            call(
                path,
                "org.freedesktop.DBus.Properties",
                "Get",
                Some(("org.freedesktop.NetworkManager.Device", "DeviceType").to_variant()),
            )
            .ok()
            .and_then(|reply| reply.child_value(0).as_variant())
            .and_then(|value| value.get::<u32>())
                == Some(2)
        })
        .ok_or_else(|| "This computer has no Wi-Fi".to_string())?;
    let section = |entries: Vec<(&str, glib::Variant)>| {
        let dict = glib::VariantDict::new(None);
        for (key, value) in entries {
            dict.insert_value(key, &value);
        }
        dict.end()
    };
    let mut settings = vec![
        (
            "connection",
            section(vec![
                ("id", network.ssid.to_variant()),
                ("type", "802-11-wireless".to_variant()),
            ]),
        ),
        (
            "802-11-wireless",
            section(vec![
                ("ssid", network.ssid.as_bytes().to_variant()),
                ("mode", "infrastructure".to_variant()),
                ("hidden", network.hidden.to_variant()),
            ]),
        ),
    ];
    match network.security.as_str() {
        "WPA" => settings.push((
            "802-11-wireless-security",
            section(vec![
                ("key-mgmt", "wpa-psk".to_variant()),
                ("psk", network.password.to_variant()),
            ]),
        )),
        "WEP" => settings.push((
            "802-11-wireless-security",
            section(vec![
                ("key-mgmt", "none".to_variant()),
                ("wep-key0", network.password.to_variant()),
            ]),
        )),
        _ => {}
    }
    let connection: HashMap<String, glib::Variant> = settings
        .into_iter()
        .map(|(name, value)| (name.to_string(), value))
        .collect();
    let device = glib::variant::ObjectPath::try_from(wifi_device.as_str())
        .map_err(|_| "NetworkManager returned an invalid device".to_string())?;
    let root = glib::variant::ObjectPath::try_from("/").map_err(|error| error.to_string())?;
    call(
        "/org/freedesktop/NetworkManager",
        "org.freedesktop.NetworkManager",
        "AddAndActivateConnection",
        Some((connection, device, root).to_variant()),
    )
    .map(|_| ())
}
