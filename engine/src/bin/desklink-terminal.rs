//! Windows' console side of DeskLink: keeps the shared terminals and shows one in a terminal window. All of it is in
//! `desklink_engine.dll` beside this file (`desklink_console` in `api.rs`); a window program has no console of its own.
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

#[cfg(not(windows))]
fn main() {}
