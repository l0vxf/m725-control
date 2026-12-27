//! Tests for the Quick mouse setup helper (Windows Mouse Properties dialog).

use m725_gui::mouse_setup::{
    mouse_properties_command, MOUSE_PROPERTIES_ARGS, MOUSE_PROPERTIES_PROGRAM,
};

#[test]
fn quick_mouse_setup_launches_the_original_windows_mouse_properties_command() {
    // Mirrors the original app's ShellExecuteW call for `windowdeviceset_1`:
    // rundll32.exe shell32.dll,Control_RunDLL main.cpl @0
    assert_eq!(MOUSE_PROPERTIES_PROGRAM, "rundll32.exe");
    assert_eq!(
        MOUSE_PROPERTIES_ARGS,
        ["shell32.dll,Control_RunDLL", "main.cpl", "@0"]
    );
    assert_eq!(
        mouse_properties_command(),
        "rundll32.exe shell32.dll,Control_RunDLL main.cpl @0"
    );
    // The keyboard page (@1) is not part of the mouse tool.
    assert!(!MOUSE_PROPERTIES_ARGS.contains(&"@1"));
}
