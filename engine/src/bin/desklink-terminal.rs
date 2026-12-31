//! The console side of DeskLink on Windows and macOS: keeps the shared terminals and shows one in a terminal window. All of
//! it is in the engine's library, which the window has beside it already (`desklink_console` in `api.rs`).
#[cfg(windows)]
fn main() {
    use std::ffi::{c_char, c_void};
    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *const c_void;
    }
    let dll = std::env::current_exe()
        .unwrap_or_default()
        .with_file_name("desklink_engine.dll");
    let path: Vec<u16> = std::os::windows::ffi::OsStrExt::encode_wide(dll.as_os_str())
        .chain([0])
        .collect();
    // SAFETY: NUL-terminated names; the function has the type `api.rs` gives it.
    let code = unsafe {
        let module = LoadLibraryW(path.as_ptr());
        let start = if module.is_null() {
            module.cast_const()
        } else {
            GetProcAddress(module, c"desklink_console".as_ptr())
        };
        if start.is_null() {
            eprintln!(
                "DeskLink is not installed completely ({}). Install it again.",
                std::io::Error::last_os_error()
            );
            std::process::exit(1);
        }
        std::mem::transmute::<*const c_void, extern "C" fn() -> i32>(start)()
    };
    if code < 0 {
        eprintln!("This program is part of DeskLink. Open DeskLink from the Start menu.");
    }
    std::process::exit(code.max(0));
}

/// In the app bundle this is in `Contents/MacOS` and the library in `Contents/Frameworks`; as Cargo builds them, they are
/// side by side.
#[cfg(target_os = "macos")]
fn main() {
    use std::ffi::{c_char, c_int, c_void, CStr, CString};
    use std::os::unix::ffi::OsStrExt;
    extern "C" {
        fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
        fn dlerror() -> *const c_char;
    }
    const RTLD_NOW: c_int = 2;
    const NAME: &str = "libdesklink_engine.dylib";
    let here = std::env::current_exe()
        .and_then(std::fs::canonicalize)
        .unwrap_or_default();
    let bundled = here.with_file_name("../Frameworks").join(NAME);
    let library = if bundled.exists() {
        bundled
    } else {
        here.with_file_name(NAME)
    };
    let path = CString::new(library.as_os_str().as_bytes()).unwrap_or_default();
    // SAFETY: NUL-terminated names; the function has the type `api.rs` gives it; macOS' reason is read at once.
    let code = unsafe {
        let library = dlopen(path.as_ptr(), RTLD_NOW);
        let start = if library.is_null() {
            library
        } else {
            dlsym(library, c"desklink_console".as_ptr())
        };
        if start.is_null() {
            let why = dlerror();
            let why = if why.is_null() {
                "its engine is missing".into()
            } else {
                CStr::from_ptr(why).to_string_lossy()
            };
            eprintln!("DeskLink is not installed completely ({why}). Install it again.");
            std::process::exit(1);
        }
        std::mem::transmute::<*mut c_void, extern "C" fn() -> i32>(start)()
    };
    if code < 0 {
        eprintln!("This program is part of DeskLink. Open DeskLink from Applications.");
    }
    std::process::exit(code.max(0));
}

#[cfg(not(any(windows, target_os = "macos")))]
fn main() {}
