//! The service: keeps one helper running in the session at the screen, whoever is signed in there. It listens to nothing.

use std::path::Path;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_EXISTS, HANDLE, WAIT_OBJECT_0,
};
use windows_sys::Win32::Security::{
    DuplicateTokenEx, SecurityImpersonation, SetTokenInformation, TokenPrimary, TokenSessionId,
    SECURITY_ATTRIBUTES, TOKEN_ALL_ACCESS,
};
use windows_sys::Win32::System::RemoteDesktop::WTSGetActiveConsoleSessionId;
use windows_sys::Win32::System::Services::*;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateProcessAsUserW, GetCurrentProcess, GetExitCodeProcess, OpenProcessToken,
    SetEvent, TerminateProcess, WaitForMultipleObjects, WaitForSingleObject, CREATE_NO_WINDOW,
    PROCESS_INFORMATION, STARTUPINFOW,
};

use super::{last_error, lid, log, store, wide, SERVICE};

/// Set when the service must end.
static STOP: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());
static STATUS: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());

pub(super) fn run() -> i32 {
    let name = wide(SERVICE);
    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: name.as_ptr().cast_mut(),
            lpServiceProc: Some(serve),
        },
        SERVICE_TABLE_ENTRYW {
            lpServiceName: std::ptr::null_mut(),
            lpServiceProc: None,
        },
    ];
    // SAFETY: a table with its closing entry, which lives as long as the call.
    i32::from(unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) } == 0)
}

fn say(state: SERVICE_STATUS_CURRENT_STATE) {
    let status = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: if state == SERVICE_RUNNING {
            SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN
        } else {
            0
        },
        dwWin32ExitCode: 0,
        dwServiceSpecificExitCode: 0,
        dwCheckPoint: 0,
        dwWaitHint: 5_000,
    };
    // SAFETY: the handle Windows gave this service.
    unsafe { SetServiceStatus(STATUS.load(Ordering::Acquire), &status) };
}

unsafe extern "system" fn told(
    control: u32,
    _: u32,
    _: *mut core::ffi::c_void,
    _: *mut core::ffi::c_void,
) -> u32 {
    if matches!(control, SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN) {
        say(SERVICE_STOP_PENDING);
        SetEvent(STOP.load(Ordering::Acquire));
    }
    0
}

/// How long to wait before the next helper. `well`: the last one ended because another person came to the screen, or
/// there was nobody to start one for; that is no fault, and who comes needs it now. One that fell over soon is started
/// again ever more slowly.
fn next_pause(last: Duration, lived: Duration, well: bool) -> Duration {
    if well || lived > Duration::from_secs(20) {
        SOON
    } else {
        (last * 2).min(Duration::from_secs(30))
    }
}

const SOON: Duration = Duration::from_millis(500);

unsafe extern "system" fn serve(_: u32, _: *mut *mut u16) {
    // Handed down to the helper, which ends by itself when it is set and so lets go of every key first.
    let shared = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: std::ptr::null_mut(),
        bInheritHandle: 1,
    };
    let stop = CreateEventW(&shared, 1, 0, std::ptr::null());
    STOP.store(stop, Ordering::Release);
    // Set by the helper, for one press of Ctrl+Alt+Del. Nobody else has it: it has no name.
    let keys = CreateEventW(&shared, 0, 0, std::ptr::null());
    let status =
        RegisterServiceCtrlHandlerExW(wide(SERVICE).as_ptr(), Some(told), std::ptr::null());
    STATUS.store(status, Ordering::Release);
    say(SERVICE_RUNNING);
    if let Err(error) = store::give_keys_back() {
        log(&error);
    }
    let mut pause = SOON;
    loop {
        // The computer lost power, or the helper fell over, while the lid setting was ours.
        lid::put_back();
        let session = WTSGetActiveConsoleSessionId();
        let started = Instant::now();
        let mut well = false;
        match (session != u32::MAX).then(|| start_helper(session, stop, keys)) {
            Some(Ok(helper)) => {
                let woken = loop {
                    let woken =
                        WaitForMultipleObjects(3, [stop, keys, helper].as_ptr(), 0, u32::MAX);
                    if woken != WAIT_OBJECT_0 + 1 {
                        break woken;
                    }
                    if let Err(error) = press_ctrl_alt_del() {
                        log(&error);
                    }
                };
                if woken == WAIT_OBJECT_0 && WaitForSingleObject(helper, 3_000) != WAIT_OBJECT_0 {
                    TerminateProcess(helper, 1);
                }
                let mut ended = 1;
                well = GetExitCodeProcess(helper, &mut ended) != 0 && ended == 0;
                CloseHandle(helper);
            }
            Some(Err(error)) => log(&error),
            // Between two sessions: somebody is signing in or out.
            None => well = true,
        }
        pause = next_pause(pause, started.elapsed(), well);
        if WaitForSingleObject(stop, pause.as_millis() as u32) == WAIT_OBJECT_0 {
            break;
        }
    }
    lid::put_back();
    say(SERVICE_STOPPED);
}

/// Presses Ctrl+Alt+Del. Windows takes it only while a setting allows it: allowed for this moment.
fn press_ctrl_alt_del() -> Result<(), String> {
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
    };
    // SAFETY: a library of the system's own folder, and its function as Microsoft documents it.
    let send: extern "system" fn(i32) = unsafe {
        let library = LoadLibraryExW(
            wide("sas.dll").as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if library.is_null() {
            return Err(last_error("This Windows cannot be sent Ctrl+Alt+Del"));
        }
        let found = GetProcAddress(library, c"SendSAS".as_ptr().cast());
        std::mem::transmute(
            found.ok_or_else(|| last_error("This Windows cannot be sent Ctrl+Alt+Del"))?,
        )
    };
    store::borrow_keys()?;
    send(0);
    // It is looked at when the keys arrive, a moment later.
    std::thread::sleep(std::time::Duration::from_millis(300));
    store::give_keys_back()
}

/// Starts the helper as the system itself, in `session`.
unsafe fn start_helper(session: u32, stop: HANDLE, keys: HANDLE) -> Result<HANDLE, String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let (mut own, mut token): (HANDLE, HANDLE) = (std::ptr::null_mut(), std::ptr::null_mut());
    if OpenProcessToken(GetCurrentProcess(), TOKEN_ALL_ACCESS, &mut own) == 0 {
        return Err(last_error("no token of our own"));
    }
    let copied = DuplicateTokenEx(
        own,
        TOKEN_ALL_ACCESS,
        std::ptr::null(),
        SecurityImpersonation,
        TokenPrimary,
        &mut token,
    );
    CloseHandle(own);
    if copied == 0 {
        return Err(last_error("the token was not copied"));
    }
    let placed = SetTokenInformation(token, TokenSessionId, (&raw const session).cast(), 4);
    let mut line = wide(&format!(
        "\"{}\" helper {} {}",
        exe.display(),
        stop as usize,
        keys as usize
    ));
    let mut desktop = wide(r"winsta0\default");
    let mut startup: STARTUPINFOW = std::mem::zeroed();
    startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    startup.lpDesktop = desktop.as_mut_ptr();
    let mut process: PROCESS_INFORMATION = std::mem::zeroed();
    let made = placed != 0
        && CreateProcessAsUserW(
            token,
            wide(&exe.display().to_string()).as_ptr(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
            CREATE_NO_WINDOW,
            std::ptr::null(),
            std::ptr::null(),
            &startup,
            &mut process,
        ) != 0;
    let error = last_error("the helper did not start");
    CloseHandle(token);
    if !made {
        return Err(error);
    }
    CloseHandle(process.hThread);
    Ok(process.hProcess)
}

/// The service manager and our service, closed when done.
struct Service {
    manager: SC_HANDLE,
    service: SC_HANDLE,
}

impl Service {
    fn open(access: u32) -> Option<Self> {
        // SAFETY: NUL-terminated names; both are closed in `drop`.
        unsafe {
            let manager = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
            if manager.is_null() {
                return None;
            }
            let service = OpenServiceW(manager, wide(SERVICE).as_ptr(), access);
            let both = Self { manager, service };
            (!service.is_null()).then_some(both)
        }
    }

    fn state(&self) -> SERVICE_STATUS_CURRENT_STATE {
        // SAFETY: a valid out pointer.
        unsafe {
            let mut status: SERVICE_STATUS = std::mem::zeroed();
            QueryServiceStatus(self.service, &mut status);
            status.dwCurrentState
        }
    }

    fn becomes(&self, state: SERVICE_STATUS_CURRENT_STATE) -> bool {
        let until = Instant::now() + Duration::from_secs(10);
        while self.state() != state {
            if Instant::now() > until {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        true
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        // SAFETY: opened by us, closed once; a null one is refused.
        unsafe {
            if !self.service.is_null() {
                CloseServiceHandle(self.service);
            }
            CloseServiceHandle(self.manager);
        }
    }
}

pub(super) fn installed() -> bool {
    Service::open(SERVICE_QUERY_STATUS).is_some()
}

pub(super) fn stop() {
    if let Some(ours) = Service::open(SERVICE_STOP | SERVICE_QUERY_STATUS) {
        // SAFETY: a valid out pointer.
        unsafe {
            let mut status: SERVICE_STATUS = std::mem::zeroed();
            ControlService(ours.service, SERVICE_CONTROL_STOP, &mut status);
        }
        ours.becomes(SERVICE_STOPPED);
    }
}

/// Marks the service for removal: it is gone once it has ended.
pub(super) fn delete() {
    if let Some(ours) = Service::open(SERVICE_STOP | SERVICE_DELETE) {
        // SAFETY: a valid out pointer.
        unsafe {
            DeleteService(ours.service);
            let mut status: SERVICE_STATUS = std::mem::zeroed();
            ControlService(ours.service, SERVICE_CONTROL_STOP, &mut status);
        }
    }
}

const SERVICE_DELETE: u32 = 0x0001_0000;

pub(super) fn install(program: &Path) -> Result<(), String> {
    // In quotes: without them Windows would first try `C:\Program.exe`.
    let line = wide(&format!("\"{}\" service", program.display()));
    let title = wide("DeskLink full control");
    // SAFETY: NUL-terminated texts, valid structs; the handles are closed.
    unsafe {
        let manager = OpenSCManagerW(
            std::ptr::null(),
            std::ptr::null(),
            SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE,
        );
        if manager.is_null() {
            return Err(last_error("Windows did not open its list of services"));
        }
        let mut service = CreateServiceW(
            manager,
            wide(SERVICE).as_ptr(),
            title.as_ptr(),
            SERVICE_ALL_ACCESS,
            SERVICE_WIN32_OWN_PROCESS,
            SERVICE_AUTO_START,
            SERVICE_ERROR_NORMAL,
            line.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
        );
        if service.is_null()
            && std::io::Error::last_os_error().raw_os_error() == Some(ERROR_SERVICE_EXISTS as i32)
        {
            service = OpenServiceW(manager, wide(SERVICE).as_ptr(), SERVICE_ALL_ACCESS);
            ChangeServiceConfigW(
                service,
                SERVICE_NO_CHANGE,
                SERVICE_AUTO_START,
                SERVICE_NO_CHANGE,
                line.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                title.as_ptr(),
            );
        }
        let ours = Service { manager, service };
        if ours.service.is_null() {
            return Err(last_error("Windows did not take the service"));
        }
        let mut words = wide(
            "Lets the devices you allowed in DeskLink use administrator windows, permission prompts and the lock screen. \
             Turn it off in DeskLink's settings.",
        );
        let about = SERVICE_DESCRIPTIONW {
            lpDescription: words.as_mut_ptr(),
        };
        ChangeServiceConfig2W(
            ours.service,
            SERVICE_CONFIG_DESCRIPTION,
            (&raw const about).cast(),
        );
        // Should it ever fall over, Windows starts it again.
        let mut again = [SC_ACTION {
            Type: SC_ACTION_RESTART,
            Delay: 2_000,
        }; 3];
        let failures = SERVICE_FAILURE_ACTIONSW {
            dwResetPeriod: 3_600,
            lpRebootMsg: std::ptr::null_mut(),
            lpCommand: std::ptr::null_mut(),
            cActions: again.len() as u32,
            lpsaActions: again.as_mut_ptr(),
        };
        ChangeServiceConfig2W(
            ours.service,
            SERVICE_CONFIG_FAILURE_ACTIONS,
            (&raw const failures).cast(),
        );
        if StartServiceW(ours.service, 0, std::ptr::null()) == 0
            && std::io::Error::last_os_error().raw_os_error()
                != Some(ERROR_SERVICE_ALREADY_RUNNING as i32)
        {
            return Err(last_error("Windows did not start the service"));
        }
        if ours.becomes(SERVICE_RUNNING) {
            Ok(())
        } else {
            Err("The service did not start in time.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_helper_that_falls_over_is_waited_for() {
        let short = Duration::from_secs(1);
        let mut pause = SOON;
        for _ in 0..10 {
            pause = next_pause(pause, short, false);
        }
        assert_eq!(pause, Duration::from_secs(30));
        assert_eq!(next_pause(pause, short, true), SOON);
        assert_eq!(next_pause(pause, Duration::from_secs(21), false), SOON);
    }
}
