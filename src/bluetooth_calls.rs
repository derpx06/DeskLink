//! A phone's calls through this computer's speaker and microphone, over
//! Bluetooth. Android keeps a call's sound away from apps, so this computer
//! is the phone's hands-free kit, as a car is: BlueZ (on the system bus)
//! pairs the phone and connects its hands-free profile, and the desktop's own
//! sound system (PipeWire or PulseAudio) carries the voice. Nothing goes over
//! DeskLink's link, and the phone's app needs no Bluetooth permission.
//!
//! May depend on: gio. Reached through [`crate::platform::HandsFree`].

use std::collections::HashSet;
use std::sync::Mutex;

use gtk::gio;
use gtk::glib::{self, prelude::*, variant::ObjectPath, Variant};

use crate::platform::{BluetoothPhone, CallAudio, PairStep};

/// The phone's side of hands-free (HFP Audio Gateway).
const PHONE_CALLS: &str = "0000111f-0000-1000-8000-00805f9b34fb";
/// This computer's side (HFP Hands-Free), registered by its sound system.
const COMPUTER_CALLS: &str = "0000111e-0000-1000-8000-00805f9b34fb";
const BLUEZ: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const AGENT_PATH: &str = "/derx06/desklink/com/BluetoothAgent";
/// How long this computer can be found while a phone is being paired.
const PAIR_SECONDS: u32 = 180;

/// Phones (Bluetooth addresses) whose hands-free profile this run connected.
static CARRYING: Mutex<Option<HashSet<String>>> = Mutex::new(None);

fn note_carrying(address: &str, on: bool) {
    if let Ok(mut set) = CARRYING.lock() {
        let set = set.get_or_insert_with(HashSet::new);
        if on {
            set.insert(address.to_string());
        } else {
            set.remove(address);
        }
    }
}

fn system_bus() -> Result<gio::DBusConnection, String> {
    gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE)
        .map_err(|error| error.to_string())
}

/// "GDBus.Error:org.bluez.Error.Failed: <what>" is (`Failed`, `<what>`).
fn bluez_error(error: &glib::Error) -> (String, String) {
    let message = error.message();
    match message
        .strip_prefix("GDBus.Error:")
        .and_then(|rest| rest.split_once(": "))
    {
        Some((name, what)) => (
            name.rsplit('.').next().unwrap_or(name).to_string(),
            what.to_string(),
        ),
        None => (String::new(), message.to_string()),
    }
}

fn call(
    bus: &gio::DBusConnection,
    path: &str,
    interface: &str,
    method: &str,
    args: Option<&Variant>,
    timeout_ms: i32,
) -> Result<Variant, glib::Error> {
    bus.call_sync(
        Some(BLUEZ),
        path,
        interface,
        method,
        args,
        None,
        gio::DBusCallFlags::NO_AUTO_START,
        timeout_ms,
        gio::Cancellable::NONE,
    )
}

fn set(
    bus: &gio::DBusConnection,
    path: &str,
    interface: &str,
    property: &str,
    value: Variant,
) -> Result<(), glib::Error> {
    call(
        bus,
        path,
        "org.freedesktop.DBus.Properties",
        "Set",
        Some(&Variant::tuple_from_iter([
            interface.to_variant(),
            property.to_variant(),
            Variant::from_variant(&value),
        ])),
        5_000,
    )
    .map(|_| ())
}

/// What BlueZ has: one adapter and the phones that can carry calls.
#[derive(Debug, Default, PartialEq, Eq)]
struct Known {
    adapter: Option<Adapter>,
    phones: Vec<BluetoothPhone>,
    /// Not paired, and answering right now: name and path.
    near: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Adapter {
    path: String,
    name: String,
    powered: bool,
    /// The sound system offers this computer as a hands-free kit.
    hands_free: bool,
}

/// Reads a `GetManagedObjects` reply (`a{oa{sa{sv}}}`).
fn known_in(objects: &Variant) -> Known {
    let mut known = Known::default();
    for entry in (0..objects.n_children()).map(|i| objects.child_value(i)) {
        let Some(path) = entry.child_value(0).str().map(str::to_string) else {
            continue;
        };
        // a{sa{sv}}: VariantDict only takes a{sv}, and asserts (a crash
        // inside a GLib callback) on anything else.
        let interfaces = entry.child_value(1);
        for interface in (0..interfaces.n_children()).map(|i| interfaces.child_value(i)) {
            let values = glib::VariantDict::new(Some(&interface.child_value(1)));
            let flag = |name: &str| values.lookup::<bool>(name).ok().flatten().unwrap_or(false);
            let word = |name: &str| values.lookup::<String>(name).ok().flatten();
            let offers = |uuid: &str| {
                values
                    .lookup::<Vec<String>>("UUIDs")
                    .ok()
                    .flatten()
                    .unwrap_or_default()
                    .iter()
                    .any(|have| have.eq_ignore_ascii_case(uuid))
            };
            match interface.child_value(0).str() {
                // The first powered adapter, else the first (a dongle beside
                // a switched-off built-in one is the one to use).
                Some(ADAPTER) => {
                    let adapter = Adapter {
                        path: path.clone(),
                        name: word("Alias").or_else(|| word("Name")).unwrap_or_default(),
                        powered: flag("Powered"),
                        hands_free: offers(COMPUTER_CALLS),
                    };
                    if known
                        .adapter
                        .as_ref()
                        .is_none_or(|have| !have.powered && adapter.powered)
                    {
                        known.adapter = Some(adapter);
                    }
                }
                Some(DEVICE) if (flag("Paired") || flag("Bonded")) && offers(PHONE_CALLS) => {
                    let Some(address) = word("Address") else {
                        continue;
                    };
                    known.phones.push(BluetoothPhone {
                        name: word("Alias")
                            .or_else(|| word("Name"))
                            .unwrap_or_else(|| address.clone()),
                        path: path.clone(),
                        address,
                        connected: flag("Connected"),
                    });
                }
                // Heard in this search (RSSI) on classic Bluetooth (Class):
                // the Bluetooth page is open on it.
                Some(DEVICE)
                    if !flag("Paired")
                        && !flag("Bonded")
                        && values.contains("RSSI")
                        && values.contains("Class") =>
                {
                    known
                        .near
                        .extend(word("Alias").map(|name| (name, path.clone())));
                }
                _ => {}
            }
        }
    }
    known.phones.sort_by(|a, b| a.name.cmp(&b.name));
    known
}

fn known(bus: &gio::DBusConnection) -> Option<Known> {
    let reply = call(
        bus,
        "/",
        "org.freedesktop.DBus.ObjectManager",
        "GetManagedObjects",
        None,
        3_000,
    )
    .ok()?;
    (reply.type_().as_str() == "(a{oa{sa{sv}}})").then(|| known_in(&reply.child_value(0)))
}

fn words(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The one unpaired device in reach with exactly this phone's name. Which
/// device it really is, the code shown on both screens settles.
fn asking_for(near: &[(String, String)], phone_name: &str) -> Option<String> {
    let wanted = words(phone_name);
    let mut same = near
        .iter()
        .filter(|(name, _)| !wanted.is_empty() && words(name) == wanted);
    match (same.next(), same.next()) {
        (Some((_, path)), None) => Some(path.clone()),
        _ => None,
    }
}

/// The paired phone meant by `phone_name`: the one chosen before (its
/// address), else the same name (case, spaces and punctuation aside), else
/// the only one whose name is inside the other. Anything less sure is asked.
fn pick(
    phones: &[BluetoothPhone],
    phone_name: &str,
    chosen: Option<&str>,
) -> Option<BluetoothPhone> {
    if let Some(phone) = chosen.and_then(|address| {
        phones
            .iter()
            .find(|phone| phone.address.eq_ignore_ascii_case(address))
    }) {
        return Some(phone.clone());
    }
    let wanted = words(phone_name);
    let mut same = phones.iter().filter(|phone| words(&phone.name) == wanted);
    if let (Some(phone), None) = (same.next(), same.next()) {
        return Some(phone.clone());
    }
    let mut near = phones.iter().filter(|phone| {
        let name = words(&phone.name);
        !name.is_empty() && !wanted.is_empty() && (name.contains(&wanted) || wanted.contains(&name))
    });
    match (near.next(), near.next()) {
        (Some(phone), None) => Some(phone.clone()),
        _ => None,
    }
}

fn status_of(known: Option<Known>, phone_name: &str, chosen: Option<&str>) -> CallAudio {
    let Some((adapter, phones)) =
        known.and_then(|known| known.adapter.map(|adapter| (adapter, known.phones)))
    else {
        return CallAudio::NoBluetooth;
    };
    if !adapter.powered {
        return CallAudio::Off;
    }
    if !adapter.hands_free {
        return CallAudio::NoHandsFree;
    }
    match pick(&phones, phone_name, chosen) {
        Some(phone) => CallAudio::Phone(phone),
        None if phones.is_empty() => CallAudio::NotPaired,
        None => CallAudio::Which(phones),
    }
}

/// Where the phone named `phone_name` stands (`chosen`: the address picked
/// for it before). Blocks: never on the main thread.
pub(crate) fn status(phone_name: &str, chosen: Option<&str>) -> CallAudio {
    let known = system_bus().ok().and_then(|bus| known(&bus));
    status_of(known, phone_name, chosen)
}

/// Switches this computer's Bluetooth on. Blocks.
pub(crate) fn power_on() -> Result<(), String> {
    let bus = system_bus()?;
    let adapter = known(&bus)
        .and_then(|known| known.adapter)
        .ok_or("This computer has no Bluetooth")?;
    set(&bus, &adapter.path, ADAPTER, "Powered", true.to_variant()).map_err(|error| {
        let (name, what) = bluez_error(&error);
        // rfkill: the switch in the desktop's own menu, or a key.
        if name == "Blocked" || what.to_lowercase().contains("rfkill") {
            "Bluetooth is blocked here: turn off airplane mode or the Bluetooth key".to_string()
        } else {
            format!("Bluetooth did not turn on ({what})")
        }
    })
}

/// BlueZ's refusal to connect, in words that say what to do.
fn connect_words(name: &str, what: &str, phone: &str) -> String {
    let what = what.to_lowercase();
    if what.contains("profile-unavailable") || name == "NotAvailable" {
        "This computer's sound system did not take the call. Restart it (log out and in), then try again".into()
    } else if what.contains("refused") || what.contains("auth") || what.contains("key") {
        format!("{phone} refused. In its Bluetooth settings, forget this computer and pair again")
    } else {
        // page-timeout, host is down, busy, timeouts.
        format!("Could not reach {phone} over Bluetooth. Turn Bluetooth on there and keep it near")
    }
}

/// Connects the phone's calls to this computer (`on`), or gives them back to
/// the phone. Blocks for as long as the radio takes.
pub(crate) fn connect(phone: &BluetoothPhone, on: bool) -> Result<(), String> {
    let result = system_bus().and_then(|bus| connect_on(&bus, phone, on));
    note_carrying(&phone.address, on && result.is_ok());
    result
}

fn connect_on(bus: &gio::DBusConnection, phone: &BluetoothPhone, on: bool) -> Result<(), String> {
    if on {
        // Trusted: BlueZ accepts it back later with nobody to ask.
        let _ = set(bus, &phone.path, DEVICE, "Trusted", true.to_variant());
    }
    let method = if on {
        "ConnectProfile"
    } else {
        "DisconnectProfile"
    };
    match call(
        bus,
        &phone.path,
        DEVICE,
        method,
        Some(&(PHONE_CALLS,).to_variant()),
        30_000,
    ) {
        Ok(_) => Ok(()),
        Err(error) => {
            let (name, what) = bluez_error(&error);
            match name.as_str() {
                "AlreadyConnected" if on => Ok(()),
                "NotConnected" if !on => Ok(()),
                _ if on => Err(connect_words(&name, &what, &phone.name)),
                _ => Err(format!(
                    "Bluetooth did not let go of {} ({what})",
                    phone.name
                )),
            }
        }
    }
}

/// Whether the phone at `address` has its calls on this computer now. Blocks.
pub(crate) fn carrying(address: &str) -> bool {
    CARRYING
        .lock()
        .ok()
        .is_some_and(|set| set.as_ref().is_some_and(|set| set.contains(address)))
        && system_bus()
            .ok()
            .and_then(|bus| known(&bus))
            .is_some_and(|known| {
                known
                    .phones
                    .iter()
                    .any(|phone| phone.address == address && phone.connected)
            })
}

const AGENT_XML: &str = r#"<node><interface name="org.bluez.Agent1">
<method name="Release"/>
<method name="RequestPinCode"><arg type="o" direction="in"/><arg type="s" direction="out"/></method>
<method name="DisplayPinCode"><arg type="o" direction="in"/><arg type="s" direction="in"/></method>
<method name="RequestPasskey"><arg type="o" direction="in"/><arg type="u" direction="out"/></method>
<method name="DisplayPasskey"><arg type="o" direction="in"/><arg type="u" direction="in"/><arg type="q" direction="in"/></method>
<method name="RequestConfirmation"><arg type="o" direction="in"/><arg type="u" direction="in"/></method>
<method name="RequestAuthorization"><arg type="o" direction="in"/></method>
<method name="AuthorizeService"><arg type="o" direction="in"/><arg type="s" direction="in"/></method>
<method name="Cancel"/>
</interface></node>"#;

/// What pairing sets on the adapter: how long first, then the switches.
const PAIRING_PROPERTIES: [&str; 4] = [
    "PairableTimeout",
    "DiscoverableTimeout",
    "Pairable",
    "Discoverable",
];

/// One pairing in progress: while it is held this computer can be found and
/// paired; dropping it puts back what it changed.
struct Pairing {
    bus: gio::DBusConnection,
    adapter: String,
    /// The adapter's own values of what pairing changes, to put back.
    before: Vec<(&'static str, Variant)>,
    registration: Option<gio::RegistrationId>,
}

impl Drop for Pairing {
    fn drop(&mut self) {
        let (bus, adapter) = (self.bus.clone(), self.adapter.clone());
        let before = std::mem::take(&mut self.before);
        if let Some(registration) = self.registration.take() {
            let _ = self.bus.unregister_object(registration);
        }
        // Off the main thread: BlueZ may take a moment to answer.
        std::thread::spawn(move || {
            let _ = call(&bus, &adapter, ADAPTER, "StopDiscovery", None, 5_000);
            for (property, value) in before {
                let _ = set(&bus, &adapter, ADAPTER, property, value);
            }
            let path = ObjectPath::try_from(AGENT_PATH).expect("valid path");
            let _ = call(
                &bus,
                "/org/bluez",
                "org.bluez.AgentManager1",
                "UnregisterAgent",
                Some(&(path,).to_variant()),
                5_000,
            );
        });
    }
}

/// Looks for phones whose Bluetooth page is open (classic Bluetooth only).
/// Without it the phone can still be paired from its own list.
fn search(bus: &gio::DBusConnection, adapter: &str) {
    let filter = glib::VariantDict::new(None);
    filter.insert("Transport", "bredr");
    let filter = Variant::tuple_from_iter([filter.end()]);
    let _ = call(
        bus,
        adapter,
        ADAPTER,
        "SetDiscoveryFilter",
        Some(&filter),
        2_000,
    );
    if let Err(error) = call(bus, adapter, ADAPTER, "StartDiscovery", None, 5_000) {
        eprintln!("[DeskLink] Bluetooth search did not start: {error}");
    }
}

/// How asking the phone to pair ended, from BlueZ's error name: `true` when
/// somebody said no (or the codes were left unanswered), `false` when the
/// radio did not get through and it can be asked again.
fn said_no(error: &str) -> bool {
    error.starts_with("Authentication")
}

/// Lets `phone_name` pair with this computer over Bluetooth for three
/// minutes, and asks it to as soon as its Bluetooth page is open (finding
/// this computer in a list that moves is the hard part). Main thread. `step` hears that the computer can be found, the code to
/// compare, the phone that paired, or why it ended. Dropping the returned
/// handle stops it.
pub(crate) fn pair(
    phone_name: &str,
    step: std::rc::Rc<dyn Fn(PairStep)>,
) -> Result<Box<dyn std::any::Any>, String> {
    let bus = system_bus()?;
    let before = known(&bus).ok_or("This computer has no Bluetooth")?;
    let adapter = before.adapter.ok_or("This computer has no Bluetooth")?;
    let interface = gio::DBusNodeInfo::for_xml(AGENT_XML)
        .ok()
        .and_then(|node| node.lookup_interface("org.bluez.Agent1"))
        .ok_or("Bluetooth pairing could not start")?;
    let bluez = bluez_owner(&bus)?;
    let asked = step.clone();
    // The device whose code the person confirmed: its hands-free connection,
    // which comes right after, is let in too.
    let confirmed = std::rc::Rc::new(std::cell::RefCell::new(None::<String>));
    let registration = bus
        .register_object(AGENT_PATH, &interface)
        .method_call(move |_, sender, _, _, method, params, invocation| {
            crate::guard("Bluetooth agent", (), || {
                // Only the Bluetooth service itself is answered.
                if sender != Some(bluez.as_str()) {
                    return refuse(invocation);
                }
                match method {
                    "RequestConfirmation" => {
                        let Some(code) = params.child_value(1).get::<u32>() else {
                            return refuse(invocation);
                        };
                        let device = params.child_value(0).str().map(str::to_string);
                        let confirmed = confirmed.clone();
                        asked(PairStep::Code {
                            code: format!("{code:06}"),
                            answer: Box::new(move |yes| {
                                if yes {
                                    confirmed.replace(device);
                                    invocation.return_value(None);
                                } else {
                                    refuse(invocation);
                                }
                            }),
                        });
                    }
                    "AuthorizeService"
                        if params.child_value(0).str().is_some_and(|device| {
                            confirmed.borrow().as_deref() == Some(device)
                        }) =>
                    {
                        invocation.return_value(None)
                    }
                    "Release" | "Cancel" => invocation.return_value(None),
                    // No code to compare, or a service before pairing: a
                    // phone always compares, so nothing else is let in.
                    _ => refuse(invocation),
                }
            })
        })
        .build()
        .map_err(|error| error.to_string())?;
    let before_pairing = PAIRING_PROPERTIES
        .iter()
        .filter_map(|property| {
            let value = call(
                &bus,
                &adapter.path,
                "org.freedesktop.DBus.Properties",
                "Get",
                Some(&(ADAPTER, *property).to_variant()),
                5_000,
            )
            .ok()?;
            Some((*property, value.child_value(0).as_variant()?))
        })
        .collect();
    let pairing = Pairing {
        bus: bus.clone(),
        adapter: adapter.path.clone(),
        before: before_pairing,
        registration: Some(registration),
    };
    let path = ObjectPath::try_from(AGENT_PATH).expect("valid path");
    let manager = |method: &str, args: Variant| {
        call(
            &bus,
            "/org/bluez",
            "org.bluez.AgentManager1",
            method,
            Some(&args),
            2_000,
        )
    };
    let words = |error: glib::Error| format!("Pairing could not start ({})", bluez_error(&error).1);
    manager("RegisterAgent", (path.clone(), "DisplayYesNo").to_variant()).map_err(words)?;
    manager("RequestDefaultAgent", (path,).to_variant()).map_err(words)?;
    for property in PAIRING_PROPERTIES {
        let value = if property.ends_with("Timeout") {
            PAIR_SECONDS.to_variant()
        } else {
            true.to_variant()
        };
        set(&bus, &adapter.path, ADAPTER, property, value).map_err(words)?;
    }
    step(PairStep::Waiting {
        computer: adapter.name,
    });
    // The new phone is found by looking: a paired one that was not there.
    let old: HashSet<String> = before
        .phones
        .into_iter()
        .map(|phone| phone.address)
        .collect();
    let alive = std::rc::Rc::new(());
    let watching = std::rc::Rc::downgrade(&alive);
    let (phone_name, adapter) = (phone_name.to_string(), adapter.path);
    glib::spawn_future_local(async move {
        let started = std::time::Instant::now();
        let look_for = |bus: &gio::DBusConnection| {
            let (bus, adapter) = (bus.clone(), adapter.clone());
            gio::spawn_blocking(move || search(&bus, &adapter))
        };
        let _ = look_for(&bus).await;
        // Closed while the search was starting: the drop came first.
        if watching.upgrade().is_none() {
            let _ = gio::spawn_blocking(move || {
                call(&bus, &adapter, ADAPTER, "StopDiscovery", None, 5_000).is_ok()
            })
            .await;
            return;
        }
        // The phone being asked, and what came of it.
        let mut asked: Option<std::thread::JoinHandle<Result<(), String>>> = None;
        loop {
            glib::timeout_future_seconds(1).await;
            if watching.upgrade().is_none() {
                return;
            }
            let look = bus.clone();
            let now = gio::spawn_blocking(move || known(&look))
                .await
                .ok()
                .flatten();
            if watching.upgrade().is_none() {
                return;
            }
            let now = now.unwrap_or_default();
            if let Some(phone) = now
                .phones
                .into_iter()
                .find(|phone| !old.contains(&phone.address))
            {
                return step(PairStep::Paired(phone));
            }
            if asked.as_ref().is_some_and(|asked| asked.is_finished()) {
                let ended = asked.take().expect("checked").join();
                match ended {
                    Ok(Err(error)) if said_no(&error) => {
                        return step(PairStep::Ended(format!(
                            "{phone_name} did not pair. Try again"
                        )));
                    }
                    Ok(Err(error)) => {
                        eprintln!("[DeskLink] Bluetooth pairing is asked again: {error}");
                        let _ = look_for(&bus).await;
                    }
                    _ => {}
                }
            } else if asked.is_none() {
                if let Some(path) = asking_for(&now.near, &phone_name) {
                    let (bus, adapter) = (bus.clone(), adapter.clone());
                    asked = Some(std::thread::spawn(move || {
                        // A search in progress makes connecting unreliable.
                        let _ = call(&bus, &adapter, ADAPTER, "StopDiscovery", None, 5_000);
                        call(&bus, &path, DEVICE, "Pair", None, 60_000)
                            .map(|_| ())
                            .map_err(|error| bluez_error(&error).0)
                    }));
                }
            }
            if started.elapsed().as_secs() >= u64::from(PAIR_SECONDS) {
                return step(PairStep::Ended(
                    "No device was paired in three minutes. Try again".into(),
                ));
            }
        }
    });
    Ok(Box::new((pairing, alive)))
}

/// The Bluetooth service's own name on the bus.
fn bluez_owner(bus: &gio::DBusConnection) -> Result<String, String> {
    bus.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "GetNameOwner",
        Some(&(BLUEZ,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        1_000,
        gio::Cancellable::NONE,
    )
    .ok()
    .and_then(|reply| reply.child_value(0).str().map(str::to_string))
    .ok_or_else(|| "The Bluetooth service is not running".to_string())
}

fn refuse(invocation: gio::DBusMethodInvocation) {
    invocation.return_dbus_error("org.bluez.Error.Rejected", "Not allowed here");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(path: &str, interface: &str, values: &glib::VariantDict) -> Variant {
        Variant::from_dict_entry(
            &ObjectPath::try_from(path).unwrap().to_variant(),
            &Variant::array_from_iter_with_type(
                glib::VariantTy::new("{sa{sv}}").unwrap(),
                [Variant::from_dict_entry(
                    &interface.to_variant(),
                    &values.end(),
                )],
            ),
        )
    }

    fn adapter(powered: bool, uuids: &[&str]) -> glib::VariantDict {
        let dict = glib::VariantDict::new(None);
        dict.insert("Powered", powered);
        dict.insert("Alias", "laptop");
        dict.insert(
            "UUIDs",
            uuids.iter().map(|u| u.to_string()).collect::<Vec<_>>(),
        );
        dict
    }

    fn device(name: &str, address: &str, paired: bool, uuids: &[&str]) -> glib::VariantDict {
        let dict = glib::VariantDict::new(None);
        dict.insert("Paired", paired);
        dict.insert("Connected", true);
        dict.insert("Address", address);
        dict.insert("Alias", name);
        dict.insert(
            "UUIDs",
            uuids.iter().map(|u| u.to_string()).collect::<Vec<_>>(),
        );
        dict
    }

    fn read(objects: Vec<Variant>) -> Option<Known> {
        Some(known_in(&Variant::array_from_iter_with_type(
            glib::VariantTy::new("{oa{sa{sv}}}").unwrap(),
            objects,
        )))
    }

    #[test]
    fn each_missing_step_is_told_apart() {
        let on = || {
            object(
                "/org/bluez/hci0",
                ADAPTER,
                &adapter(true, &[COMPUTER_CALLS]),
            )
        };
        let phone = |name: &str, address: &str| {
            object(
                &format!("/org/bluez/hci0/dev_{}", address.replace(':', "_")),
                DEVICE,
                &device(name, address, true, &[PHONE_CALLS]),
            )
        };
        let state = |objects, chosen| status_of(read(objects), "realme P3 5G", chosen);
        assert_eq!(status_of(None, "x", None), CallAudio::NoBluetooth);
        assert_eq!(state(vec![], None), CallAudio::NoBluetooth);
        let off = object(
            "/org/bluez/hci0",
            ADAPTER,
            &adapter(false, &[COMPUTER_CALLS]),
        );
        assert_eq!(state(vec![off], None), CallAudio::Off);
        let mute = object("/org/bluez/hci0", ADAPTER, &adapter(true, &[]));
        assert_eq!(state(vec![mute], None), CallAudio::NoHandsFree);
        assert_eq!(state(vec![on()], None), CallAudio::NotPaired);
        // Headphones and a phone that is not paired are not phones to use.
        let buds = object(
            "/org/bluez/hci0/dev_1",
            DEVICE,
            &device("Buds", "AA:1", true, &[COMPUTER_CALLS]),
        );
        let stranger = object(
            "/org/bluez/hci0/dev_2",
            DEVICE,
            &device("realme P3 5G", "AA:2", false, &[PHONE_CALLS]),
        );
        assert_eq!(
            state(vec![on(), buds, stranger], None),
            CallAudio::NotPaired
        );
        // The one with its name; one with another name is asked about.
        let CallAudio::Phone(found) = state(vec![on(), phone("Realme P3 5g", "AA:3")], None) else {
            panic!("found by name")
        };
        assert_eq!((found.address.as_str(), found.connected), ("AA:3", true));
        let other = || vec![on(), phone("Someone's Pixel", "AA:4")];
        assert!(matches!(state(other(), None), CallAudio::Which(list) if list.len() == 1));
        assert!(matches!(state(other(), Some("aa:4")), CallAudio::Phone(_)));
    }

    /// Found on a real tablet: its list moves while it is being read, so the
    /// computer asks. Only the phone meant, in reach, and only one of it.
    #[test]
    fn the_phone_with_its_bluetooth_page_open_is_asked_to_pair() {
        let heard = |name: &str, path: &str, paired: bool, heard: bool| {
            let dict = device(name, "AA:7", paired, &[]);
            dict.insert("Class", 0x5a020cu32);
            if heard {
                dict.insert("RSSI", -52i16);
            }
            object(path, DEVICE, &dict)
        };
        let ask = |objects| asking_for(&read(objects).unwrap().near, "Xiaomi Pad 7");
        let pad = || heard("Xiaomi Pad 7", "/pad", false, true);
        assert_eq!(
            ask(vec![pad(), heard("Buds", "/buds", false, true)]).as_deref(),
            Some("/pad")
        );
        assert_eq!(ask(vec![heard("Xiaomi Pad 7", "/a", false, false)]), None);
        assert_eq!(ask(vec![heard("Xiaomi Pad 7", "/a", true, true)]), None);
        assert_eq!(
            ask(vec![pad(), heard("xiaomi pad 7", "/twin", false, true)]),
            None
        );
        assert_eq!(asking_for(&[("".into(), "/x".into())], ""), None);
        assert!(said_no("AuthenticationCanceled") && said_no("AuthenticationFailed"));
        assert!(!said_no("ConnectionAttemptFailed") && !said_no(""));
    }

    #[test]
    fn two_phones_of_one_name_are_asked_about() {
        let phone = |address: &str| BluetoothPhone {
            path: format!("/{address}"),
            address: address.into(),
            name: "Pixel 9".into(),
            connected: false,
        };
        let both = [phone("AA:1"), phone("AA:2")];
        assert_eq!(pick(&both, "Pixel 9", None), None);
        assert_eq!(pick(&both, "Pixel 9", Some("AA:2")), Some(both[1].clone()));
        assert_eq!(
            pick(&both[..1], "Pixel 9 of Ann", None),
            Some(both[0].clone())
        );
        assert_eq!(pick(&both[..1], "", None), None);
    }

    #[test]
    fn a_failure_says_what_to_do() {
        let error = glib::Error::new(
            gio::IOErrorEnum::DbusError,
            "GDBus.Error:org.bluez.Error.Failed: br-connection-page-timeout",
        );
        let (name, what) = bluez_error(&error);
        assert_eq!(
            (name.as_str(), what.as_str()),
            ("Failed", "br-connection-page-timeout")
        );
        assert!(connect_words(&name, &what, "Pixel").starts_with("Could not reach Pixel"));
        assert!(
            connect_words("NotAvailable", "br-connection-profile-unavailable", "Pixel")
                .contains("sound system")
        );
        assert!(connect_words("Failed", "br-connection-refused", "Pixel").contains("pair again"));
    }
}
