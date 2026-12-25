//! Its name and icon in Windows' permission prompt, and questions in today's looks.
fn main() {
    println!("cargo:rerun-if-changed=control.rc");
    println!("cargo:rerun-if-changed=control.manifest");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        embed_resource::compile("control.rc", embed_resource::NONE)
            .manifest_required()
            .unwrap();
    }
}
