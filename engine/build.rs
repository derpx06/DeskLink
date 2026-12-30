//! The terminal window's name and icon in Windows: without them its window and taskbar button show a blank program's.
fn main() {
    println!("cargo:rerun-if-changed=terminal.rc");
    let version = concat!("\"", env!("CARGO_PKG_VERSION"), "\"");
    assert!(
        include_str!("terminal.rc").contains(version),
        "terminal.rc is not at {version}"
    );
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        embed_resource::compile_for("terminal.rc", ["desklink-terminal"], embed_resource::NONE)
            .manifest_optional()
            .unwrap();
    }
}
