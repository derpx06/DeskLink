//! Its name and icon in Windows' permission prompt, and questions in today's looks.
fn main() {
    println!("cargo:rerun-if-changed=control.rc");
    println!("cargo:rerun-if-changed=control.manifest");
    let version = concat!("\"", env!("CARGO_PKG_VERSION"), "\"");
    assert!(
        include_str!("control.rc").contains(version),
        "control.rc is not at {version}"
    );
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        embed_resource::compile("control.rc", embed_resource::NONE)
            .manifest_required()
            .unwrap();
    }
}
