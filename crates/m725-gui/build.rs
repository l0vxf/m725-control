//! Embed the application icon and version info into the Windows executable so
//! Explorer, the taskbar and shortcuts show the M725 Control mark instead of
//! the generic executable icon, and the file properties read "M725 Control".
//!
//! `assets/m725.rc` compiles `assets/m725.ico` (the same mark used for the
//! runtime window icon, see `icons.rs`) plus the VERSIONINFO block into
//! `assets/m725-icon.res` with the Windows SDK resource compiler:
//!
//! ```text
//! cd crates/m725-gui/assets
//! rc /nologo /fo m725-icon.res m725.rc
//! ```
//!
//! Only the MSVC linker accepts `.res` objects directly; other targets build
//! without an embedded resource and keep the runtime window icon.

fn main() {
    println!("cargo:rerun-if-changed=assets/m725.rc");
    println!("cargo:rerun-if-changed=assets/m725.ico");
    println!("cargo:rerun-if-changed=assets/m725-icon.res");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_env == "msvc" {
        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
        let res = std::path::Path::new(&manifest_dir)
            .join("assets")
            .join("m725-icon.res");
        if res.exists() {
            println!("cargo:rustc-link-arg-bins={}", res.display());
        }
    }
}
