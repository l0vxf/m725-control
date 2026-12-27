//! Build script for the M725 Control installer.
//!
//! 1. Embeds the staged single-file app (`dist/m725-gui.exe`, or the path in
//!    `M725_APP_EXE`) into the installer binary. When the app has not been
//!    staged yet, an empty placeholder is embedded so the workspace still
//!    builds; such an installer reports a clear error if run.
//! 2. Links `setup.res` (icon, version info, manifest and the two dialogs
//!    compiled from `setup.rc`) into the Windows MSVC executable, the same way
//!    the GUI links its icon resource.
//!
//! Regenerate the resources after editing `setup.rc` or `setup.manifest`, from
//! this crate's folder:
//!
//! ```text
//! rc /nologo /fo setup.res setup.rc
//! ```

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=M725_APP_EXE");
    println!("cargo:rerun-if-changed=setup.rc");
    println!("cargo:rerun-if-changed=setup.manifest");
    println!("cargo:rerun-if-changed=setup.res");

    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("crate lives under crates/m725-setup");
    let app = std::env::var_os("M725_APP_EXE")
        .map(PathBuf::from)
        .unwrap_or_else(|| workspace_root.join("dist").join("m725-gui.exe"));
    println!("cargo:rerun-if-changed={}", app.display());

    let payload = out_dir.join("m725-gui.exe");
    let has_app = match std::fs::read(&app) {
        Ok(bytes) if !bytes.is_empty() => {
            std::fs::write(&payload, &bytes).expect("write app payload");
            true
        }
        _ => {
            std::fs::write(&payload, b"").expect("write empty app payload");
            false
        }
    };
    println!("cargo:rustc-env=M725_SETUP_HAS_APP={}", u8::from(has_app));
    if !has_app {
        println!(
            "cargo:warning=m725-setup: {} not found; building setup.exe without an app payload. \
             Run tools/package-installer.ps1 (which stages the release app first).",
            app.display()
        );
    }

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os == "windows" && target_env == "msvc" {
        let res = manifest_dir.join("setup.res");
        if res.exists() {
            println!("cargo:rustc-link-arg-bins={}", res.display());
        }
    }
}
