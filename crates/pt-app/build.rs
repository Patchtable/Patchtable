//! Build script: on Windows it embeds the program icon and the version information (`assets/patchtable.rc`) into
//! `patchtable.exe`. On other systems it does nothing.
fn main() {
    println!("cargo:rerun-if-changed=assets/patchtable.rc");
    println!("cargo:rerun-if-changed=assets/patchtable.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("assets/patchtable.rc", embed_resource::NONE).manifest_required().unwrap();
    }
}
