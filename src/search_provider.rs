//! GNOME Shell search: `org.gnome.Shell.SearchProvider2` at
//! `/derx06/desklink/com/SearchProvider`. Typing in the Activities overview
//! finds this computer's shared terminals (open one at the desk), recent
//! transfers (open the file), every action "Find anything" (Ctrl+K) lists
//! for the paired phones (ring, send, lock, screen, ...), note titles and the
//! contacts they share (show one).
//!
//! GNOME reads providers from `gnome-shell/search-providers/*.ini` under the
//! data dirs. Packages install `data/derx06.desklink.com.search-provider.ini`;
//! a Flatpak exports the same file (`--export-file`, picked up by the host's
//! `exports/share`); for any other install the app writes it to
//! `~/.local/share/gnome-shell/search-providers/` itself at startup.

use std::path::PathBuf;

use gtk::gio;
use gtk::glib::{self, Variant};
use gtk::prelude::*;

use crate::application::DesklinkApplication;
use crate::device_links::daemon::DaemonCommand;

pub const PATH: &str = "/derx06/desklink/com/SearchProvider";
const INTERFACE: &str = "org.gnome.Shell.SearchProvider2";
const INI_NAME: &str = "derx06.desklink.com.search-provider.ini";
/// The provider description, as installed.
pub(crate) const INI: &str = "[Shell Search Provider]
DesktopId=derx06.desklink.com.desktop
BusName=derx06.desklink.com
ObjectPath=/derx06/desklink/com/SearchProvider
Version=2
";

const XML: &str = r#"<node>
  <interface name="org.gnome.Shell.SearchProvider2">
    <method name="GetInitialResultSet">
      <arg type="as" name="terms" direction="in"/>
      <arg type="as" name="results" direction="out"/>
    </method>
    <method name="GetSubsearchResultSet">
      <arg type="as" name="previous_results" direction="in"/>
      <arg type="as" name="terms" direction="in"/>
      <arg type="as" name="results" direction="out"/>
    </method>
    <method name="GetResultMetas">
      <arg type="as" name="identifiers" direction="in"/>
      <arg type="aa{sv}" name="metas" direction="out"/>
    </method>
    <method name="ActivateResult">
      <arg type="s" name="identifier" direction="in"/>
      <arg type="as" name="terms" direction="in"/>
      <arg type="u" name="timestamp" direction="in"/>
    </method>
    <method name="LaunchSearch">
      <arg type="as" name="terms" direction="in"/>
      <arg type="u" name="timestamp" direction="in"/>
    </method>
  </interface>
</node>"#;

/// Something search can find.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Candidate {
    /// `terminal:<id>`, `transfer:<path>`, `act:<device>:<title>` (a palette action), `note:<id>`,
    /// `dial:<device>:<number>`, `contact:<device>:<uid>`.
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) icon: &'static str,
    /// What a search term is matched against, lowercased.
    haystack: String,
    /// The name alone, lowercased: all a two-letter term is matched against.
    name_lower: String,
}

impl Candidate {
    fn new(id: String, name: String, description: String, icon: &'static str, words: &str) -> Self {
        let haystack = format!("{name} {description} {words}").to_lowercase();
        let name_lower = name.to_lowercase();
        Self {
            name_lower,
            id,
            name,
            description,
            icon,
            haystack,
        }
    }
}

/// What there is to find now.
pub(crate) struct Sources<'a> {
    pub(crate) terminals: &'a [crate::device_links::pty::registry::SessionInfo],
    pub(crate) transfers: &'a [crate::device_links::transfer_log::LoggedFile],
    /// The palette's actions for each paired phone (and this computer's own):
    /// the same list "Find anything" draws.
    pub(crate) actions: &'a [crate::window::SearchAction],
    /// Notes: id and title (only the title is searched and shown).
    pub(crate) notes: &'a [(String, String)],
    /// The contacts paired phones share: phone id, phone name, contact.
    pub(crate) contacts: &'a [(String, String, crate::device_links::contacts::Contact)],
}

/// Every result, in the order shown.
pub(crate) fn candidates(sources: &Sources) -> Vec<Candidate> {
    let mut found = Vec::new();
    for action in sources.actions {
        found.push(Candidate::new(
            format!("act:{}:{}", action.device, action.title),
            action.title.clone(),
            action.subtitle.clone(),
            action.icon,
            &action.keywords,
        ));
    }
    for (id, title) in sources.notes {
        found.push(Candidate::new(
            format!("note:{id}"),
            title.clone(),
            "Note".to_string(),
            "desklink-edit-note-symbolic",
            "",
        ));
    }
    for session in sources
        .terminals
        .iter()
        .filter(|session| session.exit_status.is_none())
    {
        found.push(Candidate::new(
            format!("terminal:{}", session.id),
            crate::terminal_previews::display_title(&session.title),
            match &session.cwd {
                Some(folder) => format!("Shared terminal · {folder}"),
                None => "Shared terminal".to_string(),
            },
            "utilities-terminal-symbolic",
            "terminal shell",
        ));
    }
    for file in sources.transfers.iter().take(10) {
        found.push(Candidate::new(
            format!("transfer:{}", file.path.to_string_lossy()),
            file.name.clone(),
            if file.incoming {
                format!("Received from {}", file.device_name)
            } else {
                format!("Sent to {}", file.device_name)
            },
            if file.incoming {
                "folder-download-symbolic"
            } else {
                "document-send-symbolic"
            },
            "file transfer",
        ));
    }
    for (device, phone, contact) in sources.contacts {
        let detail = contact
            .phones
            .first()
            .map(|number| number.number.clone())
            .or_else(|| contact.emails.first().cloned());
        let mut words: Vec<String> = contact
            .phones
            .iter()
            .flat_map(|number| {
                [
                    number.number.clone(),
                    number.number.chars().filter(char::is_ascii_digit).collect(),
                ]
            })
            .collect();
        words.extend(contact.emails.iter().cloned());
        words.extend(contact.org.iter().cloned());
        found.push(Candidate::new(
            format!("contact:{device}:{}", contact.uid),
            contact.name.clone(),
            match detail {
                Some(detail) => format!("{detail} · Contact on {phone}"),
                None => format!("Contact on {phone}"),
            },
            "avatar-default-symbolic",
            &words.join(" "),
        ));
    }
    found
}

/// A typed phone number: "Call <number>" with the first phone that can
/// (`callers`: connected phones taking call requests, id and name).
pub(crate) fn dial_candidate(callers: &[(String, String)], terms: &[String]) -> Option<Candidate> {
    let number = crate::device_links::calls::dial_number(&terms.join(" "))?;
    let (id, name) = callers.first()?;
    Some(Candidate::new(
        format!("dial:{id}:{number}"),
        format!("Call {number}"),
        format!("With {name}"),
        "call-start-symbolic",
        "",
    ))
}

/// The "Call" result a `dial:` id stands for, while that phone can still
/// call.
fn dial_from_id(callers: &[(String, String)], id: &str) -> Option<Candidate> {
    let (device, number) = id.strip_prefix("dial:")?.split_once(':')?;
    let caller = callers.iter().find(|(known, _)| known == device)?;
    dial_candidate(std::slice::from_ref(caller), &[number.to_string()])
        .filter(|candidate| candidate.id == id)
}

/// Connected phones that take call requests: id and name.
fn callers(app: &DesklinkApplication) -> Vec<(String, String)> {
    app.daemon_handle()
        .map(|daemon| {
            daemon
                .devices()
                .into_iter()
                .filter(|device| device.trusted && device.feature_transport_ready)
                .filter(|device| {
                    device.incoming_capabilities.iter().any(|capability| {
                        capability == crate::device_links::packet::PACKET_TYPE_TELEPHONY_REQUEST
                    })
                })
                .map(|device| (device.id, device.name))
                .collect()
        })
        .unwrap_or_default()
}

/// What search shows for `terms`: every result there is, and the ids found
/// (a number to call first).
pub(crate) fn search(app: &DesklinkApplication, terms: &[String]) -> (Vec<Candidate>, Vec<String>) {
    let mut all = current(app);
    let mut found = matching(&all, terms);
    if let Some(dial) = dial_candidate(&callers(app), terms) {
        found.insert(0, dial.id.clone());
        all.push(dial);
    }
    (all, found)
}

/// The ids of `candidates` that contain every term (case-insensitive).
pub(crate) fn matching(candidates: &[Candidate], terms: &[String]) -> Vec<String> {
    let terms: Vec<String> = terms
        .iter()
        .map(|term| term.trim().to_lowercase())
        .filter(|term| !term.is_empty())
        .collect();
    // One letter matches nearly everything: nothing is answered until there
    // are at least two characters to look for.
    if terms.iter().all(|term| term.chars().count() < 2) {
        return Vec::new();
    }
    let found = candidates
        .iter()
        .filter(|candidate| {
            terms.iter().all(|term| {
                // Hidden words and descriptions ("ring find phone", "file
                // transfer") only answer a term of three letters or more:
                // "in" or "fi" would list everything.
                if term.chars().count() >= 3 {
                    candidate.haystack.contains(term)
                } else {
                    candidate.name_lower.contains(term)
                }
            })
        })
        .collect::<Vec<_>>();
    // Whole-word hits ("ring" in "Ring Pixel") before partial ones ("ring"
    // in "Bring"), the given order among equals.
    let exact = |candidate: &Candidate| {
        terms.iter().all(|term| {
            candidate
                .haystack
                .split(|c: char| !c.is_alphanumeric())
                .any(|word| word == term)
        })
    };
    let (mut first, rest): (Vec<_>, Vec<_>) = found.into_iter().partition(|c| exact(c));
    first.extend(rest);
    first
        .into_iter()
        .map(|candidate| candidate.id.clone())
        .collect()
}

type ContactCache = (
    Option<u64>,
    Vec<(String, String)>,
    Vec<(String, String, crate::device_links::contacts::Contact)>,
);

thread_local! {
    /// The contacts search looks through, and what they were built for.
    static CONTACTS: std::cell::RefCell<ContactCache> =
        const { std::cell::RefCell::new((None, Vec::new(), Vec::new())) };
}

/// Paired phones' contacts, connected or not: the cache is local. Built
/// again only when the contacts or the phones changed, and without photos:
/// a search runs several times per keystroke on the main loop. Also read by
/// the window's "Find anything".
pub(crate) fn paired_contacts(
    app: &DesklinkApplication,
) -> Vec<(String, String, crate::device_links::contacts::Contact)> {
    let phones_now: Vec<(String, String)> = app
        .daemon_handle()
        .map(|daemon| daemon.devices())
        .unwrap_or_default()
        .into_iter()
        .filter(|device| device.trusted)
        .map(|device| (device.id, device.name))
        .collect();
    let generation = crate::device_links::contacts::generation();
    CONTACTS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.0 != Some(generation) || cache.1 != phones_now {
            let list: Vec<_> = phones_now
                .iter()
                .flat_map(|(id, name)| {
                    crate::device_links::contacts::list_for_search(id)
                        .into_iter()
                        .map(move |contact| (id.clone(), name.clone(), contact))
                })
                .collect();
            *cache = (Some(generation), phones_now.clone(), list);
        }
        cache.2.clone()
    })
}

thread_local! {
    /// The actions, built at most once a second: a search asks several times a keystroke.
    static ACTIONS: std::cell::RefCell<Option<(std::time::Instant, Vec<crate::window::SearchAction>)>> =
        const { std::cell::RefCell::new(None) };
}

fn paired_devices(app: &DesklinkApplication) -> Vec<crate::device_links::device::DeviceView> {
    app.daemon_handle()
        .map(|daemon| {
            daemon
                .devices()
                .into_iter()
                .filter(|device| device.trusted)
                .collect()
        })
        .unwrap_or_default()
}

fn current_actions(app: &DesklinkApplication) -> Vec<crate::window::SearchAction> {
    ACTIONS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((at, actions)) = cache.as_ref() {
            if at.elapsed() < std::time::Duration::from_secs(1) {
                return actions.clone();
            }
        }
        let actions = crate::window::search_actions_for(&paired_devices(app));
        *cache = Some((std::time::Instant::now(), actions.clone()));
        actions
    })
}

pub(crate) fn current(app: &DesklinkApplication) -> Vec<Candidate> {
    let terminals = crate::terminal_previews::sessions();
    let transfers = crate::device_links::transfer_log::recent();
    let actions = current_actions(app);
    let notes: Vec<(String, String)> = crate::device_links::notes::notes()
        .into_iter()
        .filter(|note| !note.deleted)
        .take(200)
        .map(|note| {
            let title = if note.title.trim().is_empty() {
                note.body
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_string()
            } else {
                note.title.trim().to_string()
            };
            (note.id, title)
        })
        .filter(|(_, title)| !title.is_empty())
        .collect();
    let contacts = paired_contacts(app);
    candidates(&Sources {
        terminals: &terminals,
        transfers: &transfers,
        actions: &actions,
        notes: &notes,
        contacts: &contacts,
    })
}

fn metas(candidates: &[Candidate], ids: &[String]) -> Variant {
    let dicts = ids.iter().filter_map(|id| {
        let candidate = candidates.iter().find(|candidate| &candidate.id == id)?;
        let dict = glib::VariantDict::new(None);
        dict.insert("id", &candidate.id);
        dict.insert("name", &candidate.name);
        dict.insert("description", &candidate.description);
        // An icon the theme lacks (the app's own set) falls back to DeskLink's.
        let themed = gio::ThemedIcon::from_names(&[candidate.icon, "derx06.desklink.com-symbolic"]);
        let icon = IconExt::to_string(&themed)
            .map(|icon| icon.to_string())
            .unwrap_or_else(|| candidate.icon.to_string());
        dict.insert("gicon", icon.as_str());
        Some(dict.end())
    });
    Variant::array_from_iter_with_type(glib::VariantTy::VARDICT, dicts)
}

/// Does what result `id` stands for.
pub(crate) fn activate(app: &DesklinkApplication, id: &str) {
    let Some((kind, rest)) = id.split_once(':') else {
        return;
    };
    // Asked first, in the window, like every dial: the search provider is on
    // the session bus, where any process can call ActivateResult.
    if kind == "dial" {
        if let (Some(_), Some((device, number))) =
            (dial_from_id(&callers(app), id), rest.split_once(':'))
        {
            app.dial_with(number, device);
        }
        return;
    }
    // Only what search itself offered: the id is looked up again.
    if !current(app).iter().any(|candidate| candidate.id == id) {
        return;
    }
    match kind {
        "terminal" => crate::device_links::pty::desk::open_on_desktop(rest),
        "transfer" => {
            let uri = gio::File::for_path(rest).uri();
            if gio::AppInfo::launch_default_for_uri(&uri, gio::AppLaunchContext::NONE).is_err() {
                // No path: file names are personal data.
                eprintln!("[Search] Could not open a received file");
            }
        }
        "contact" => {
            if let Some((device, uid)) = rest.split_once(':') {
                let window = app.main_window();
                window.present();
                window.show_contact(device, uid);
            }
        }
        "ring" => {
            if let Some(daemon) = app.daemon_handle() {
                daemon.send(DaemonCommand::SendFindPhone(rest.to_string()));
            }
        }
        // Any action of the palette: found again in the current list, and
        // run as "Find anything" runs it (a blocked one explains itself).
        "act" => {
            if let Some((device, title)) = rest.split_once(':') {
                let window = app.main_window();
                let quiet = current_actions(app).iter().any(|action| {
                    action.device == device && action.title == title && !action.needs_window
                });
                if !quiet {
                    window.present();
                }
                crate::window::run_search_action(&window, &paired_devices(app), device, title);
            }
        }
        "note" => {
            let window = app.main_window();
            window.present();
            window.open_note(rest);
        }
        _ => {}
    }
}

/// Exports the provider on the application's connection.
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
        .method_call(
            move |connection, sender, _, _, method, params, invocation| {
                crate::guard("search provider call", (), || {
                    let Some(app) = weak.upgrade() else {
                        return invocation.return_value(None);
                    };
                    // Contact names, file names and terminal titles are for the
                    // Shell only: anyone else on the session bus gets nothing.
                    if !crate::shell_dbus::caller_owns(&connection, &["org.gnome.Shell"], sender) {
                        return invocation.return_value(
                            match method {
                                "GetInitialResultSet" | "GetSubsearchResultSet" => {
                                    Some(Variant::tuple_from_iter([
                                        Vec::<String>::new().to_variant()
                                    ]))
                                }
                                "GetResultMetas" => Some(Variant::tuple_from_iter([
                                    Variant::array_from_iter_with_type(
                                        glib::VariantTy::VARDICT,
                                        std::iter::empty::<Variant>(),
                                    ),
                                ])),
                                _ => None,
                            }
                            .as_ref(),
                        );
                    }
                    match method {
                        "GetInitialResultSet" => {
                            let terms = params.get::<(Vec<String>,)>().unwrap_or_default().0;
                            let (_, found) = search(&app, &terms);
                            invocation.return_value(Some(&(found,).to_variant()));
                        }
                        "GetSubsearchResultSet" => {
                            let (previous, terms) = params
                                .get::<(Vec<String>, Vec<String>)>()
                                .unwrap_or_default();
                            // A number typed further is a new "Call" result.
                            let found: Vec<String> = search(&app, &terms)
                                .1
                                .into_iter()
                                .filter(|id| previous.contains(id) || id.starts_with("dial:"))
                                .collect();
                            invocation.return_value(Some(&(found,).to_variant()));
                        }
                        "GetResultMetas" => {
                            let ids = params.get::<(Vec<String>,)>().unwrap_or_default().0;
                            let mut all = current(&app);
                            let callers = callers(&app);
                            all.extend(ids.iter().filter_map(|id| dial_from_id(&callers, id)));
                            let metas = metas(&all, &ids);
                            invocation.return_value(Some(&Variant::tuple_from_iter([metas])));
                        }
                        "ActivateResult" => {
                            if let Some(id) =
                                params.try_child_value(0).and_then(|id| id.get::<String>())
                            {
                                activate(&app, &id);
                            }
                            invocation.return_value(None);
                        }
                        _ => {
                            app.activate();
                            invocation.return_value(None);
                        }
                    }
                })
            },
        )
        .build();
    if let Err(error) = registered {
        eprintln!("[Search] Could not export {PATH}: {error}");
    }
}

/// Where the provider description goes for this user, unless a package or
/// a Flatpak export already provides one.
fn user_ini() -> Option<PathBuf> {
    let installed = glib::system_data_dirs().iter().any(|dir| {
        dir.join("gnome-shell/search-providers")
            .join(INI_NAME)
            .exists()
    });
    (!installed).then(|| {
        glib::user_data_dir()
            .join("gnome-shell/search-providers")
            .join(INI_NAME)
    })
}

/// Writes the provider description for this user when it is missing or
/// different (GNOME reads it at its next start).
pub fn install_description() {
    // Only GNOME Shell reads these.
    if !crate::shell_dbus::is_gnome(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default()) {
        return;
    }
    let Some(path) = user_ini() else {
        return;
    };
    if std::fs::read_to_string(&path).ok().as_deref() == Some(INI) {
        return;
    }
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, INI));
    if let Err(error) = written {
        eprintln!("[Search] Could not write {}: {error}", path.display());
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::device_links::pty::registry::SessionInfo;
    use crate::device_links::transfer_log::LoggedFile;

    /// DESKINT-7: a two-letter term meets names only, never hidden words.
    #[test]
    fn two_letters_match_names_and_hidden_words_need_three() {
        let ring = Candidate::new(
            "ring:p".into(),
            "Ring Pixel".into(),
            "Make it ring".into(),
            "x",
            "find phone",
        );
        let found = |term: &str| matching(std::slice::from_ref(&ring), &[term.to_string()]);
        assert_eq!(found("ri").len(), 1, "in the name");
        assert!(found("fi").is_empty(), "only in a hidden word");
        assert_eq!(found("fin").len(), 1);
    }

    fn sources_and<R>(run: impl FnOnce(&Sources) -> R) -> R {
        let terminals = [
            SessionInfo {
                id: "t1".into(),
                title: "-bash".into(),
                rows: 24,
                cols: 80,
                exit_status: None,
                desk_window: false,
                phone_size: false,
                phone_holder: None,
                cwd: Some("~/api".into()),
                started_at: 0,
                shell: Some("bash".into()),
            },
            SessionInfo {
                id: "t2".into(),
                title: "htop".into(),
                rows: 24,
                cols: 80,
                exit_status: Some(0),
                desk_window: false,
                phone_size: false,
                phone_holder: None,
                cwd: None,
                started_at: 0,
                shell: None,
            },
        ];
        let transfers = [LoggedFile {
            ts: 1,
            device_id: "p1".into(),
            device_name: "Pixel".into(),
            name: "boarding-pass.pdf".into(),
            path: "/home/me/Downloads/boarding-pass.pdf".into(),
            size: 10,
            incoming: true,
        }];
        let actions = [ring_action("p1", "Pixel")];
        let contacts = [(
            "p1".to_string(),
            "Pixel".to_string(),
            crate::device_links::contacts::parse_vcard(
                "u:1",
                "FN:Mara Lindqvist\nTEL:+46 70-123 45 67\nEMAIL:mara@example.org",
            )
            .unwrap(),
        )];
        run(&Sources {
            terminals: &terminals,
            transfers: &transfers,
            actions: &actions,
            notes: &[],
            contacts: &contacts,
        })
    }

    /// The palette's Ring row for a phone, as search lists it.
    pub(crate) fn ring_action(device: &str, name: &str) -> crate::window::SearchAction {
        crate::window::SearchAction {
            device: device.into(),
            title: "Ring".into(),
            subtitle: format!("Find {name}"),
            icon: "desklink-notifications-symbolic",
            keywords: "find phone ring locate".into(),
            target: crate::window::PaletteTarget::Page("devices"),
            needs_window: false,
        }
    }

    #[test]
    fn every_kind_of_result_is_found_by_its_words() {
        sources_and(|sources| {
            let all = candidates(sources);
            let ids = |terms: &[&str]| {
                matching(
                    &all,
                    &terms
                        .iter()
                        .map(|term| term.to_string())
                        .collect::<Vec<_>>(),
                )
            };
            assert_eq!(ids(&["ring"]), ["act:p1:Ring"]);
            assert_eq!(
                ids(&["PIXEL", "find"]),
                ["act:p1:Ring"],
                "case-insensitive, all terms"
            );
            assert_eq!(
                ids(&["api"]),
                ["terminal:t1"],
                "a running terminal, by folder"
            );
            assert!(ids(&["htop"]).is_empty(), "an ended one is not offered");
            assert!(ids(&["deploy"]).is_empty(), "run commands are gone");
            assert_eq!(
                ids(&["boarding"]),
                ["transfer:/home/me/Downloads/boarding-pass.pdf"]
            );
            // A shared contact, by name, number (as typed or digits) or email.
            for terms in [&["mara"][..], &["lindq"], &["701234567"], &["example.org"]] {
                assert_eq!(ids(terms), ["contact:p1:u:1"], "{terms:?}");
            }
            assert!(ids(&[]).is_empty() && ids(&["  "]).is_empty());
            assert!(ids(&["nothing-like-this"]).is_empty());
        });
    }

    #[test]
    fn a_typed_number_offers_a_call_with_the_phone() {
        let callers = [("p1".to_string(), "Pixel".to_string())];
        let terms =
            |text: &str| -> Vec<String> { text.split_whitespace().map(str::to_string).collect() };
        let call = dial_candidate(&callers, &terms("+1 555 0100")).unwrap();
        assert_eq!(call.id, "dial:p1:+15550100");
        assert_eq!(call.name, "Call +15550100");
        assert_eq!(call.description, "With Pixel");
        assert_eq!(dial_from_id(&callers, &call.id), Some(call));
        assert!(dial_candidate(&callers, &terms("deploy")).is_none());
        assert!(
            dial_candidate(&[], &terms("5550100")).is_none(),
            "no phone can call"
        );
        assert!(
            dial_from_id(&callers, "dial:p2:5550100").is_none(),
            "another phone"
        );
        assert!(
            dial_from_id(&callers, "dial:p1:555-0100").is_none(),
            "not as offered"
        );
    }

    #[test]
    fn result_metas_carry_name_description_and_icon() {
        sources_and(|sources| {
            let all = candidates(sources);
            let metas = metas(&all, &["ring:p1".to_string(), "gone".to_string()]);
            assert_eq!(metas.n_children(), 1, "unknown ids are skipped");
            let meta = glib::VariantDict::new(Some(&metas.child_value(0)));
            assert_eq!(
                meta.lookup::<String>("name").unwrap().unwrap(),
                "Ring Pixel"
            );
            assert_eq!(
                meta.lookup::<String>("description").unwrap().unwrap(),
                "Find your device"
            );
            assert!(meta
                .lookup::<String>("gicon")
                .unwrap()
                .unwrap()
                .contains("audio-volume-high"));
        });
    }

    #[test]
    fn the_description_names_this_app() {
        assert!(INI.contains("BusName=derx06.desklink.com"));
        assert!(INI.contains(&format!("ObjectPath={PATH}")));
        assert!(INI.contains("Version=2"));
    }

    /// One typed character matches nearly everything: it answers nothing.
    #[test]
    fn a_one_character_search_answers_nothing() {
        let all = vec![Candidate::new(
            "ring:p".into(),
            "Ring Pixel".into(),
            "Find your device".into(),
            "audio-volume-high-symbolic",
            "ring find phone",
        )];
        assert!(matching(&all, &["r".to_string()]).is_empty());
        assert_eq!(
            matching(&all, &["ri".to_string()]),
            vec!["ring:p".to_string()]
        );
        assert!(matching(&all, &["r".to_string(), " ".to_string()]).is_empty());
    }
}
