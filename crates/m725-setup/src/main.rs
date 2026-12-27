//! `m725-setup` — per-user Windows installer and uninstaller for M725 Control.
//!
//! Built by `tools/package-installer.ps1` as `dist/setup.exe`, with the
//! single-file app (`dist/m725-gui.exe`) embedded in the binary. The same
//! binary, copied into the install folder as `uninstall.exe`, removes the app
//! again (`uninstall.exe --uninstall`), so the installer and uninstaller are
//! both standalone executables.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(windows)]
mod imp;

#[cfg(windows)]
fn main() {
    imp::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("m725-setup builds the Windows installer only.");
    std::process::exit(1);
}
