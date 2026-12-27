//! Quick mouse setup: open the Windows Mouse Properties dialog.
//!
//! The original M725 app's `windowdeviceset_1` button runs
//! `ShellExecuteW(NULL, "open", "rundll32.exe", "shell32.dll,Control_RunDLL
//! main.cpl @0", NULL, SW_SHOW)`. This module mirrors that command. It changes
//! nothing by itself and never talks to the mouse; the user edits pointer
//! speed, double-click speed and pointer precision in the Windows dialog.

/// Executable the original app launches.
pub const MOUSE_PROPERTIES_PROGRAM: &str = "rundll32.exe";

/// Arguments passed to `rundll32.exe`, in order.
pub const MOUSE_PROPERTIES_ARGS: [&str; 3] = ["shell32.dll,Control_RunDLL", "main.cpl", "@0"];

/// The exact command line the original app runs for the mouse page (`main.cpl
/// @0`). Kept as a string for docs, tooltips and tests.
pub fn mouse_properties_command() -> String {
    format!("{MOUSE_PROPERTIES_PROGRAM} {}", MOUSE_PROPERTIES_ARGS.join(" "))
}

/// Open the Windows Mouse Properties dialog (Control Panel `main.cpl @0`).
///
/// Windows only; other platforms return a plain explanation. `rundll32.exe`
/// is spawned directly (no shell, no waiting) so the dialog opens on the
/// user's desktop like the original app's `ShellExecuteW(..., SW_SHOW)`.
#[cfg(target_os = "windows")]
pub fn open_mouse_properties() -> Result<(), String> {
    use std::process::Command;

    Command::new(MOUSE_PROPERTIES_PROGRAM)
        .args(MOUSE_PROPERTIES_ARGS)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not open the Windows mouse settings: {e}"))
}

/// Non-Windows stub: the Windows Mouse Properties dialog does not exist here.
#[cfg(not(target_os = "windows"))]
pub fn open_mouse_properties() -> Result<(), String> {
    Err(
        "Quick mouse setup opens the Windows Mouse Properties dialog and is only available on Windows."
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_matches_original_shell_execute_arguments() {
        assert_eq!(MOUSE_PROPERTIES_PROGRAM, "rundll32.exe");
        assert_eq!(
            MOUSE_PROPERTIES_ARGS,
            ["shell32.dll,Control_RunDLL", "main.cpl", "@0"]
        );
        assert_eq!(
            mouse_properties_command(),
            "rundll32.exe shell32.dll,Control_RunDLL main.cpl @0"
        );
    }
}
