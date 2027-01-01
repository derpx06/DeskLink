//! Windows Firewall: whether a phone that scans the code gets through to DeskLink, and letting it through. The installer
//! adds the same rule; this is for a computer where it was refused, removed or never asked.

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows::core::{w, HSTRING};
use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED};
use windows::Win32::NetworkManagement::WindowsFirewall::{
    INetFwPolicy2, NetFwPolicy2, NET_FW_PROFILE_TYPE2,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

use super::registry;
use serde_json::{json, Value};

const RULES: &str =
    r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";
/// The same as an organisation sets them, which the list above does not have.
const POLICY_RULES: &str = r"SOFTWARE\Policies\Microsoft\WindowsFirewall\FirewallRules";
/// Where a "No" to the installer is kept, so an update does not ask again (removed by DeskLink.iss).
const OURS: &str = r"Software\DeskLink";
const REFUSED: &str = "FirewallRefused";
pub(crate) const NEED: &str = "firewall";
/// The need while Windows blocks every incoming connection: no rule helps, only the switch itself.
pub(crate) const NEED_SWITCH: &str = "firewall-blocks-all";
/// Windows Security at "Firewall & network protection", where that switch is.
pub(crate) const PAGE: &str = "windowsdefender://network/";
/// How old an answer may be: the person can change the firewall in Windows' own settings too.
const FRESH: Duration = Duration::from_secs(10);
/// The same while nothing is in the way: every rule is read for an answer, and there are hundreds.
const FRESH_WHEN_OPEN: Duration = Duration::from_secs(60);

/// The kinds of network: a home or work domain, a private one, a public one.
const KINDS: [(i32, &str); 3] = [(1, "Domain"), (2, "Private"), (4, "Public")];

#[derive(Debug, Clone, Copy, PartialEq)]
enum Wall {
    /// No rule lets DeskLink in, or one keeps it out.
    Rules,
    /// "Blocks all incoming connections, including those in the list of allowed apps".
    Switch,
}

static LAST: Mutex<Option<(Instant, Option<Wall>)>> = Mutex::new(None);

/// What stands in the way of a phone, if anything does, as `state::need` says one.
pub(crate) fn need() -> Option<Value> {
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    let fresh = |wall: Option<Wall>| wall.map_or(FRESH_WHEN_OPEN, |_| FRESH);
    let wall = match *last {
        Some((at, wall)) if at.elapsed() < fresh(wall) => wall,
        _ => {
            let wall = wall();
            *last = Some((Instant::now(), wall));
            wall
        }
    };
    let (id, title, detail, button) = match wall? {
        Wall::Rules => (
            NEED,
            "Windows Firewall keeps your devices out",
            "They cannot reach DeskLink on this computer until it is allowed. Windows asks you to confirm.",
            "Allow",
        ),
        Wall::Switch => (
            NEED_SWITCH,
            "Windows blocks all incoming connections",
            "Your devices cannot reach this computer. In Windows Security, choose the active network and turn off \
             \u{201c}Blocks all incoming connections\u{201d}.",
            "Open Windows Security",
        ),
    };
    Some(json!({ "id": id, "on_phone": false, "title": title, "detail": detail, "button": button }))
}

fn wall() -> Option<Wall> {
    let program = std::env::current_exe().ok()?;
    // Who cannot be asked is not in the way: a wrong warning would never go.
    let guarded = guarded_kinds().ok()?;
    in_the_way(&guarded, &rules(), &program.to_string_lossy())
}

/// What stands between a device and `program` on networks of these kinds, each with whether it blocks everything.
fn in_the_way(guarded: &[(&str, bool)], rules: &[String], program: &str) -> Option<Wall> {
    if guarded.iter().any(|(_, all)| *all) {
        return Some(Wall::Switch);
    }
    (guarded.iter())
        .any(|(kind, _)| !lets_in(rules, program, kind))
        .then_some(Wall::Rules)
}

fn rules() -> Vec<String> {
    let mut all = registry::machine_texts(RULES);
    all.extend(registry::machine_texts(POLICY_RULES));
    all
}

/// The kinds of the networks this computer is on now where the firewall is on, and whether it blocks everything there.
fn guarded_kinds() -> windows::core::Result<Vec<(&'static str, bool)>> {
    // SAFETY: plain COM calls. The thread is one of the engine's own, which hold no apartment of another kind.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let policy: INetFwPolicy2 = CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)?;
        let now = policy.CurrentProfileTypes()?;
        KINDS
            .into_iter()
            .filter(|(bit, _)| now & bit != 0)
            .filter_map(|(bit, name)| {
                let kind = NET_FW_PROFILE_TYPE2(bit);
                match policy.get_FirewallEnabled(kind) {
                    Ok(on) => on.as_bool().then(|| {
                        let all = policy.get_BlockAllInboundTraffic(kind);
                        Ok((name, all.is_ok_and(|all| all.as_bool())))
                    }),
                    Err(error) => Some(Err(error)),
                }
            })
            .collect()
    }
}

/// Whether the rules let anybody in to `program` on a network of this kind. One that blocks wins, as it does in Windows.
fn lets_in(rules: &[String], program: &str, kind: &str) -> bool {
    let mut allowed = false;
    for rule in rules {
        let has = |field: &str| rule.split('|').any(|part| part.eq_ignore_ascii_case(field));
        let kinds = || {
            rule.split('|')
                .filter_map(|part| part.strip_prefix("Profile="))
        };
        if !has("Active=TRUE")
            || !has("Dir=In")
            || !has(&format!("App={program}"))
            || (kinds().next().is_some() && !kinds().any(|one| one.eq_ignore_ascii_case(kind)))
        {
            continue;
        }
        if has("Action=Block") {
            return false;
        }
        allowed |= has("Action=Allow");
    }
    allowed
}

/// What an administrator runs: every rule about the program goes (one that blocks would win over ours), then ours comes.
pub(crate) fn command(program: &str) -> String {
    let rule = "netsh advfirewall firewall";
    format!(
        "/d /c \"{rule} delete rule name=all program=\"{program}\" & {rule} add rule name=\"DeskLink\" dir=in \
         action=allow program=\"{program}\" enable=yes profile=any\""
    )
}

/// Lets the devices in, with Windows asking the person first. `done` gets why not. It returns at once.
pub(crate) fn allow(done: impl FnOnce(&'static str) + Send + 'static) {
    std::thread::spawn(move || {
        crate::guard("firewall", (), || {
            let asked = std::env::current_exe()
                .map_err(|error| error.to_string())
                .and_then(|program| run(&program));
            *LAST.lock().unwrap_or_else(PoisonError::into_inner) = None;
            match asked {
                Ok(true) if wall().is_some() => done(
                    "Windows did not take the change. Your organisation or another security program may manage this firewall.",
                ),
                Ok(true) => {}
                Ok(false) => done(
                    "Nothing was changed. Without it your devices may not reach this computer. If somebody else manages this computer, ask them.",
                ),
                Err(error) => {
                    eprintln!("[DeskLink] The firewall could not be changed: {error}");
                    done("Windows did not let DeskLink ask. Allow DeskLink in Windows Security, Firewall & network protection.");
                }
            }
            crate::device_links::daemon::state::wake_ui();
        })
    });
}

/// For the installer: lets the devices in to the app beside this program, asking only when something is in the way and
/// the person has not said no before: DeskLink's own "Allow" is there for a change of mind.
pub(crate) fn let_in_app() -> i32 {
    let Ok(app) = std::env::current_exe().map(|exe| exe.with_file_name("DeskLink.exe")) else {
        return 1;
    };
    let shut = guarded_kinds().is_ok_and(|_| {
        let rules = rules();
        // Every kind, not only today's: the computer is taken to other networks.
        (KINDS.iter()).any(|(_, kind)| !lets_in(&rules, &app.to_string_lossy(), kind))
    });
    if !shut {
        return 0;
    }
    if registry::user_text(OURS, REFUSED).is_some() {
        return 1;
    }
    match run(&app) {
        Ok(true) => 0,
        Ok(false) => {
            if let Err(error) = registry::set_user_text(OURS, REFUSED, "1") {
                eprintln!("[DeskLink] The answer about the firewall could not be kept: {error}");
            }
            1
        }
        Err(error) => {
            eprintln!("[DeskLink] The firewall could not be changed: {error}");
            1
        }
    }
}

/// False when the person said no.
fn run(program: &Path) -> Result<bool, String> {
    let program = program.to_string_lossy();
    // `cmd` reads these as more than letters, inside quotes too.
    if program.contains(['%', '"', '!', '^']) {
        return Err(format!("the folder's name cannot be given: {program}"));
    }
    // By its full path, from Windows itself and not the environment, which any program of the person's can change: an
    // administrator must not be given a `cmd.exe` of somebody else's.
    let mut folder = [0u16; 260];
    // SAFETY: a buffer of the size it is given with.
    let length = unsafe { GetSystemDirectoryW(Some(&mut folder)) } as usize;
    if length == 0 || length >= folder.len() {
        return Err(windows::core::Error::from_thread().message());
    }
    let shell = Path::new(&String::from_utf16_lossy(&folder[..length])).join("cmd.exe");
    let (shell, words) = (
        HSTRING::from(shell.as_path()),
        HSTRING::from(command(&program)),
    );
    let mut asked = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: windows::core::PCWSTR(shell.as_ptr()),
        lpParameters: windows::core::PCWSTR(words.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: the texts outlive the call, and the process handle is closed once.
    unsafe {
        if let Err(error) = ShellExecuteExW(&mut asked) {
            return match error.code() == ERROR_CANCELLED.to_hresult() {
                true => Ok(false),
                false => Err(error.message()),
            };
        }
        WaitForSingleObject(asked.hProcess, INFINITE);
        let _ = CloseHandle(asked.hProcess);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = r"C:\Users\Åsa B\AppData\Local\Programs\DeskLink\DeskLink.exe";

    fn rule(action: &str, more: &str) -> String {
        format!(
            r"v2.33|Action={action}|Active=TRUE|Dir=In|{more}App={}|Name=DeskLink|",
            APP.to_uppercase()
        )
    }

    #[test]
    fn a_rule_lets_in_only_where_it_applies_and_a_block_wins() {
        assert!(!lets_in(&[], APP, "Public"));
        assert!(lets_in(&[rule("Allow", "")], APP, "Public"));
        let private = rule("Allow", "Protocol=6|Profile=Private|");
        assert!(lets_in(std::slice::from_ref(&private), APP, "Private"));
        assert!(!lets_in(std::slice::from_ref(&private), APP, "Public"));
        // What Windows writes after its own question was closed without an answer.
        let refused = rule("Block", "Protocol=6|Profile=Public|");
        assert!(!lets_in(&[rule("Allow", ""), refused], APP, "Public"));
        assert!(!lets_in(&[rule("Allow", "")], r"C:\other.exe", "Public"));
        let off = rule("Allow", "").replace("TRUE", "FALSE");
        assert!(!lets_in(&[off], APP, "Public"));
    }

    #[test]
    fn the_switch_that_blocks_everything_wins_over_a_rule() {
        let rules = [rule("Allow", "")];
        assert_eq!(in_the_way(&[("Public", false)], &rules, APP), None);
        assert_eq!(in_the_way(&[], &[], APP), None);
        assert_eq!(
            in_the_way(&[("Private", false)], &[], APP),
            Some(Wall::Rules)
        );
        assert_eq!(
            in_the_way(&[("Private", false), ("Public", true)], &rules, APP),
            Some(Wall::Switch)
        );
    }

    #[test]
    fn this_computers_firewall_can_be_read() {
        guarded_kinds().unwrap();
        assert!(registry::machine_texts(RULES).len() > 20);
    }
}
