//! Windows installer / uninstaller implementation.
//!
//! Interactive runs show a small Win32 dialog (resources from `setup.rc`):
//! `setup.exe` installs the embedded app, the copy installed as
//! `uninstall.exe` removes it. Silent switches are used by the automated
//! installer test and for scripted installs:
//!
//! ```text
//! setup.exe --silent [--dir PATH] [--no-desktop] [--no-start-menu] [--log PATH]
//! uninstall.exe --uninstall --silent [--log PATH]
//! ```
//!
//! Installing is per-user, no elevation: the app lands in
//! `%LOCALAPPDATA%\Programs\M725 Control`, with a Start Menu shortcut, an
//! optional Desktop shortcut, and a standard "Apps & features" uninstall entry
//! under `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\M725 Control`.
//! User data under `%LOCALAPPDATA%\M725Control` is left in place by the
//! uninstaller.
//!
//! Test hooks (environment variables; unset in normal use):
//! - `M725_SETUP_START_MENU` — override the Start Menu Programs folder
//! - `M725_SETUP_DESKTOP` — override the Desktop folder
//! - `M725_SETUP_UNINSTALL_SUBKEY` — override the HKCU uninstall registry key

use std::cell::RefCell;
use std::ffi::{c_void, OsStr};
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows::core::{Interface, PCWSTR, GUID};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::UI::Controls::{CheckDlgButton, IsDlgButtonChecked, BST_CHECKED, BST_UNCHECKED};
use windows::Win32::UI::Shell::{
    IShellLinkW, SHGetKnownFolderPath, ShellLink, FOLDERID_Desktop, FOLDERID_LocalAppData,
    FOLDERID_Programs, KF_FLAG_DEFAULT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DialogBoxParamW, EndDialog, GetDlgItem, MessageBoxW, SetDlgItemTextW, ShowWindow, IDCANCEL,
    IDOK, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, SW_HIDE, WM_CLOSE, WM_COMMAND, WM_INITDIALOG,
};

const APP_NAME: &str = "M725 Control";
const APP_TITLE: &str = "M725 Control Setup";
const APP_VERSION: &str = "0.1.0";
const APP_PUBLISHER: &str = "mayzen";
const APP_SUPPORT_DIR: &str = "M725Control";
const APP_EXE: &str = "m725-gui.exe";
const UNINSTALL_EXE: &str = "uninstall.exe";
const DEFAULT_UNINSTALL_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\M725 Control";

/// The single-file app staged by `tools/package-release.ps1` and copied into
/// OUT_DIR by `build.rs`. Empty when the app had not been staged at build time.
const APP_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/m725-gui.exe"));

// Control and dialog resource IDs, matching setup.rc. The standard button IDs
// are 1 (IDOK) and 2 (IDCANCEL); 1003+ are custom controls.
const DIALOG_INSTALL: u16 = 100;
const DIALOG_UNINSTALL: u16 = 101;
const IDC_TITLE: i32 = 1004;
const IDC_BODY: i32 = 1005;
const IDC_PATH: i32 = 1006;
const IDC_DESKTOP: i32 = 1007;
const IDC_LAUNCH: i32 = 1008;
const IDC_PATH_CAPTION: i32 = 1009;
const ID_BUTTON_OK: i32 = 1;
const ID_BUTTON_CANCEL: i32 = 2;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

// ---------------------------------------------------------------------------
// Command line and environment
// ---------------------------------------------------------------------------

#[derive(Debug, Default, PartialEq)]
struct Options {
    silent: bool,
    uninstall: bool,
    install_dir: Option<PathBuf>,
    no_desktop: bool,
    no_start_menu: bool,
    no_launch: bool,
    launch: bool,
    log: Option<PathBuf>,
}

fn parse_args<I, S>(args: I) -> Result<Options, String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let args: Vec<String> = args.into_iter().map(Into::into).collect();
    let mut opts = Options::default();
    let mut i = 0usize;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "--silent" || arg.eq_ignore_ascii_case("/S") || arg.eq_ignore_ascii_case("/SILENT") {
            opts.silent = true;
        } else if arg == "--uninstall" || arg.eq_ignore_ascii_case("/UNINSTALL") {
            opts.uninstall = true;
        } else if arg == "--no-desktop" {
            opts.no_desktop = true;
        } else if arg == "--no-start-menu" {
            opts.no_start_menu = true;
        } else if arg == "--no-launch" {
            opts.no_launch = true;
        } else if arg == "--launch" {
            opts.launch = true;
        } else if arg == "--dir" || arg.starts_with("--dir=") {
            let value = option_value(&args, &mut i, arg.strip_prefix("--dir="), "--dir")?;
            opts.install_dir = Some(PathBuf::from(value));
        } else if arg == "--log" || arg.starts_with("--log=") {
            let value = option_value(&args, &mut i, arg.strip_prefix("--log="), "--log")?;
            opts.log = Some(PathBuf::from(value));
        } else {
            return Err(format!("Unknown argument: {arg}"));
        }
        i += 1;
    }
    Ok(opts)
}

fn option_value(
    args: &[String],
    i: &mut usize,
    inline: Option<&str>,
    name: &str,
) -> Result<String, String> {
    if let Some(value) = inline {
        if !value.is_empty() {
            return Ok(value.to_string());
        }
        return Err(format!("{name} needs a value"));
    }
    *i += 1;
    args.get(*i)
        .cloned()
        .ok_or_else(|| format!("{name} needs a value"))
}

#[derive(Debug, Clone)]
struct Env {
    default_install_dir: PathBuf,
    start_menu_dir: PathBuf,
    desktop_dir: PathBuf,
    uninstall_subkey: String,
}

fn resolve_env() -> Result<Env, String> {
    let local = known_folder(&FOLDERID_LocalAppData)?;
    let start_menu_dir = match std::env::var_os("M725_SETUP_START_MENU") {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => known_folder(&FOLDERID_Programs)?,
    };
    let desktop_dir = match std::env::var_os("M725_SETUP_DESKTOP") {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => known_folder(&FOLDERID_Desktop)?,
    };
    let uninstall_subkey = std::env::var("M725_SETUP_UNINSTALL_SUBKEY")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_UNINSTALL_SUBKEY.to_string());
    Ok(Env {
        default_install_dir: local.join("Programs").join(APP_NAME),
        start_menu_dir,
        desktop_dir,
        uninstall_subkey,
    })
}

fn known_folder(id: &GUID) -> Result<PathBuf, String> {
    unsafe {
        let raw = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)
            .map_err(|e| format!("Cannot locate a user folder: {e}"))?;
        let mut len = 0usize;
        while *raw.0.add(len) != 0 {
            len += 1;
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(raw.0, len));
        CoTaskMemFree(Some(raw.0 as *const c_void));
        Ok(PathBuf::from(text))
    }
}

// ---------------------------------------------------------------------------
// Wide strings, dialogs and logging helpers
// ---------------------------------------------------------------------------

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(std::iter::once(0)).collect()
}

fn wstr(text: &str) -> Vec<u16> {
    wide(OsStr::new(text))
}

fn message(parent: Option<HWND>, text: &str, caption: &str, flags: u32) -> i32 {
    let text_w = wstr(text);
    let caption_w = wstr(caption);
    unsafe {
        MessageBoxW(
            parent,
            PCWSTR(text_w.as_ptr()),
            PCWSTR(caption_w.as_ptr()),
            windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE(flags),
        )
        .0
    }
}

fn write_log(path: Option<&Path>, lines: &[String], result: &Result<(), String>) {
    let Some(path) = path else { return };
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    let mut text = String::new();
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    match result {
        Ok(()) => text.push_str("result: ok\n"),
        Err(error) => {
            text.push_str("result: error\n");
            text.push_str(error);
            text.push('\n');
        }
    }
    let _ = fs::write(path, text);
}

// ---------------------------------------------------------------------------
// Install / uninstall core (shared by the dialog and silent mode)
// ---------------------------------------------------------------------------

struct InstallRequest<'a> {
    install_dir: &'a Path,
    /// `None` skips the Start Menu shortcut (`--no-start-menu`).
    start_menu_dir: Option<&'a Path>,
    /// `None` skips the Desktop shortcut (checkbox unchecked / `--no-desktop`).
    desktop_dir: Option<&'a Path>,
    uninstall_subkey: &'a str,
}

struct UninstallRequest<'a> {
    install_dir: &'a Path,
    start_menu_dir: &'a Path,
    desktop_dir: &'a Path,
    uninstall_subkey: &'a str,
}

fn install(req: &InstallRequest<'_>, log: &mut Vec<String>) -> Result<(), String> {
    if APP_BYTES.is_empty() {
        return Err("This setup.exe was built without the M725 Control app payload. \
                    Rebuild it with tools\\package-installer.ps1."
            .to_string());
    }

    let dir = req.install_dir;
    fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;

    let app_path = dir.join(APP_EXE);
    fs::write(&app_path, APP_BYTES).map_err(|e| {
        format!(
            "Cannot write {}: {e}\n\nClose M725 Control and try again.",
            app_path.display()
        )
    })?;
    log.push(format!("app written: {} ({} bytes)", app_path.display(), APP_BYTES.len()));

    let self_exe = std::env::current_exe().map_err(|e| format!("Cannot locate setup.exe: {e}"))?;
    let uninstall_path = dir.join(UNINSTALL_EXE);
    if self_exe != uninstall_path {
        fs::copy(&self_exe, &uninstall_path)
            .map_err(|e| format!("Cannot write {}: {e}", uninstall_path.display()))?;
        log.push(format!("uninstaller written: {}", uninstall_path.display()));
    }

    if let Some(start_menu_dir) = req.start_menu_dir {
        let lnk = start_menu_dir.join(format!("{APP_NAME}.lnk"));
        create_shortcut(&lnk, &app_path, APP_NAME)?;
        log.push(format!("start menu shortcut: {}", lnk.display()));
    }
    if let Some(desktop_dir) = req.desktop_dir {
        let lnk = desktop_dir.join(format!("{APP_NAME}.lnk"));
        create_shortcut(&lnk, &app_path, APP_NAME)?;
        log.push(format!("desktop shortcut: {}", lnk.display()));
    }

    let app_size = fs::metadata(&app_path).map(|m| m.len()).unwrap_or(0);
    let uninstall_size = fs::metadata(&uninstall_path).map(|m| m.len()).unwrap_or(0);
    write_uninstall_entry(req.uninstall_subkey, dir, app_size + uninstall_size)?;
    log.push(format!("uninstall entry: HKCU\\{}", req.uninstall_subkey));
    log.push(format!("installed: {}", app_path.display()));
    Ok(())
}

fn uninstall(req: &UninstallRequest<'_>, log: &mut Vec<String>) -> Result<(), String> {
    let dir = req.install_dir;
    let app_path = dir.join(APP_EXE);
    if app_path.exists() {
        fs::remove_file(&app_path).map_err(|e| {
            format!(
                "Cannot remove {}: {e}\n\nClose M725 Control and try again.",
                app_path.display()
            )
        })?;
        log.push(format!("app removed: {}", app_path.display()));
    }

    for (label, folder) in [
        ("start menu", req.start_menu_dir),
        ("desktop", req.desktop_dir),
    ] {
        let lnk = folder.join(format!("{APP_NAME}.lnk"));
        match fs::remove_file(&lnk) {
            Ok(()) => log.push(format!("{label} shortcut removed: {}", lnk.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Cannot remove {}: {e}", lnk.display())),
        }
    }

    remove_uninstall_entry(req.uninstall_subkey, log)?;
    Ok(())
}

/// After the in-folder `uninstall.exe` has removed the app, move the running
/// uninstaller out of the folder (Windows allows renaming a running exe),
/// remove the now-empty folder, and delete the renamed file a moment later.
fn detach_and_remove_self(install_dir: &Path, log: &mut Vec<String>) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if exe.parent() != Some(install_dir) {
        return;
    }
    let parent = install_dir.parent().unwrap_or(install_dir);
    let tmp = parent.join(format!(".m725-uninstall-{}.tmp", std::process::id()));
    if let Err(e) = fs::rename(&exe, &tmp) {
        log.push(format!(
            "could not move the uninstaller for cleanup ({}): {}",
            exe.display(),
            e
        ));
        return;
    }
    match fs::remove_dir(install_dir) {
        Ok(()) => log.push(format!("removed folder: {}", install_dir.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => log.push(format!(
            "install folder kept with remaining files ({e}): {}",
            install_dir.display()
        )),
    }
    // raw_arg keeps cmd.exe's `/C command & command` line intact (std would
    // otherwise quote the whole string and break the nested path quotes).
    let _ = Command::new("cmd.exe")
        .arg("/C")
        .raw_arg(format!(
            "ping 127.0.0.1 -n 2 >NUL & del /F /Q \"{}\"",
            tmp.display()
        ))
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

// ---------------------------------------------------------------------------
// Shortcuts (COM IShellLink) and registry ("Apps & features")
// ---------------------------------------------------------------------------

fn create_shortcut(lnk: &Path, target: &Path, description: &str) -> Result<(), String> {
    if let Some(parent) = lnk.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
    }
    let target_w = wide(target.as_os_str());
    let folder_w = wide(target.parent().unwrap_or(Path::new("")).as_os_str());
    let description_w = wstr(description);
    let lnk_w = wide(lnk.as_os_str());
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("Cannot create the Start Menu / Desktop shortcut: {e}"))?;
        link.SetPath(PCWSTR(target_w.as_ptr()))
            .map_err(|e| format!("shortcut target: {e}"))?;
        link.SetWorkingDirectory(PCWSTR(folder_w.as_ptr()))
            .map_err(|e| format!("shortcut folder: {e}"))?;
        link.SetDescription(PCWSTR(description_w.as_ptr()))
            .map_err(|e| format!("shortcut description: {e}"))?;
        link.SetIconLocation(PCWSTR(target_w.as_ptr()), 0)
            .map_err(|e| format!("shortcut icon: {e}"))?;
        let file: IPersistFile = link.cast().map_err(|e| format!("shortcut file: {e}"))?;
        file.Save(PCWSTR(lnk_w.as_ptr()), true)
            .map_err(|e| format!("Cannot write {}: {e}", lnk.display()))?;
    }
    Ok(())
}

fn write_uninstall_entry(subkey: &str, install_dir: &Path, size: u64) -> Result<(), String> {
    let app_path = install_dir.join(APP_EXE);
    let uninstall_path = install_dir.join(UNINSTALL_EXE);
    let uninstall_cmd = format!("\"{}\" --uninstall", uninstall_path.display());
    let quiet_cmd = format!("\"{}\" --uninstall --silent", uninstall_path.display());
    let install_location = format!("{}\\", install_dir.display());
    let subkey_w = wstr(subkey);

    let mut key = HKEY(std::ptr::null_mut());
    unsafe {
        let rc = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        );
        if rc != windows::Win32::Foundation::ERROR_SUCCESS {
            return Err(format!(
                "Cannot create the uninstall entry (registry error {}).",
                rc.0
            ));
        }
        let result = (|| -> Result<(), String> {
            reg_sz(key, "DisplayName", APP_NAME)?;
            reg_sz(key, "DisplayVersion", APP_VERSION)?;
            reg_sz(key, "Publisher", APP_PUBLISHER)?;
            reg_sz(key, "DisplayIcon", &app_path.display().to_string())?;
            reg_sz(key, "InstallLocation", &install_location)?;
            reg_sz(key, "UninstallString", &uninstall_cmd)?;
            reg_sz(key, "QuietUninstallString", &quiet_cmd)?;
            reg_dword(key, "NoModify", 1)?;
            reg_dword(key, "NoRepair", 1)?;
            reg_dword(
                key,
                "EstimatedSize",
                ((size + 1023) / 1024).min(u32::MAX as u64) as u32,
            )?;
            reg_sz(key, "InstallDate", &install_date())?;
            Ok(())
        })();
        let _ = RegCloseKey(key);
        result
    }
}

fn remove_uninstall_entry(subkey: &str, log: &mut Vec<String>) -> Result<(), String> {
    let subkey_w = wstr(subkey);
    unsafe {
        let rc = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(subkey_w.as_ptr()));
        if rc == windows::Win32::Foundation::ERROR_SUCCESS
            || rc == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND
        {
            log.push(format!("uninstall entry removed: HKCU\\{subkey}"));
            Ok(())
        } else {
            Err(format!(
                "Cannot remove the uninstall entry (registry error {}).",
                rc.0
            ))
        }
    }
}

unsafe fn reg_set(key: HKEY, name: &str, ty: REG_VALUE_TYPE, data: &[u8]) -> Result<(), String> {
    let name_w = wstr(name);
    let rc = RegSetValueExW(key, PCWSTR(name_w.as_ptr()), None, ty, Some(data));
    if rc == windows::Win32::Foundation::ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("registry value {name}: error {}", rc.0))
    }
}

unsafe fn reg_sz(key: HKEY, name: &str, value: &str) -> Result<(), String> {
    let mut bytes = Vec::with_capacity((value.len() + 1) * 2);
    for unit in value.encode_utf16().chain(std::iter::once(0)) {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    reg_set(key, name, REG_SZ, &bytes)
}

unsafe fn reg_dword(key: HKEY, name: &str, value: u32) -> Result<(), String> {
    reg_set(key, name, REG_DWORD, &value.to_le_bytes())
}

/// `YYYYMMDD` for the registry `InstallDate` value (UTC).
fn install_date() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
    format!("{year:04}{month:02}{day:02}")
}

/// Days since 1970-01-01 to `(year, month, day)` (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (if month <= 2 { year + 1 } else { year }, month, day)
}

// ---------------------------------------------------------------------------
// Interactive dialogs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UiMode {
    Install,
    Uninstall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UiStage {
    Confirm,
    Done,
}

#[derive(Debug, Clone)]
struct UiState {
    mode: UiMode,
    stage: UiStage,
    install_dir: PathBuf,
    start_menu_dir: PathBuf,
    desktop_dir: PathBuf,
    uninstall_subkey: String,
    desktop_shortcut: bool,
    launch: bool,
    uninstalled: bool,
}

thread_local! {
    static STATE: RefCell<Option<UiState>> = const { RefCell::new(None) };
}

unsafe fn set_text(hwnd: HWND, id: i32, text: &str) {
    let text_w = wstr(text);
    let _ = SetDlgItemTextW(hwnd, id, PCWSTR(text_w.as_ptr()));
}

unsafe fn hide(hwnd: HWND, id: i32) {
    if let Ok(control) = GetDlgItem(Some(hwnd), id) {
        let _ = ShowWindow(control, SW_HIDE);
    }
}

unsafe fn set_checked(hwnd: HWND, id: i32, checked: bool) {
    let _ = CheckDlgButton(hwnd, id, if checked { BST_CHECKED } else { BST_UNCHECKED });
}

unsafe fn is_checked(hwnd: HWND, id: i32) -> bool {
    IsDlgButtonChecked(hwnd, id) == BST_CHECKED.0
}

unsafe extern "system" fn dialog_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    _lparam: LPARAM,
) -> isize {
    match msg {
        WM_INITDIALOG => {
            init_dialog(hwnd);
            1
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as i32;
            if id == ID_BUTTON_OK {
                on_ok(hwnd);
                1
            } else if id == ID_BUTTON_CANCEL {
                let _ = EndDialog(hwnd, ID_BUTTON_CANCEL as isize);
                1
            } else {
                0
            }
        }
        WM_CLOSE => {
            let _ = EndDialog(hwnd, ID_BUTTON_CANCEL as isize);
            1
        }
        _ => 0,
    }
}

unsafe fn init_dialog(hwnd: HWND) {
    let Some(state) = STATE.with(|s| s.borrow().clone()) else {
        return;
    };
    match state.mode {
        UiMode::Install => {
            set_text(hwnd, IDC_TITLE, &format!("Install {APP_NAME}"));
            let body = format!(
                "Version {APP_VERSION}. Configuration app for the Redragon M725-LIT mouse \
                 over USB cable or a 2.4 GHz receiver."
            );
            set_text(hwnd, IDC_BODY, &body);
            set_text(hwnd, IDC_PATH, &state.install_dir.display().to_string());
            set_checked(hwnd, IDC_DESKTOP, state.desktop_shortcut);
            set_checked(hwnd, IDC_LAUNCH, state.launch);
            set_text(hwnd, IDOK.0, "Install");
        }
        UiMode::Uninstall => {
            let body = format!(
                "Remove {APP_NAME} from this user's account?\n\nThe app and its shortcuts \
                 will be removed. Backups, profiles and macros in \
                 %LOCALAPPDATA%\\{APP_SUPPORT_DIR} are kept."
            );
            set_text(hwnd, IDC_BODY, &body);
            set_text(hwnd, IDOK.0, "Uninstall");
        }
    }
}

unsafe fn on_ok(hwnd: HWND) {
    let Some((mode, stage)) = STATE.with(|s| {
        s.borrow()
            .as_ref()
            .map(|state| (state.mode, state.stage))
    }) else {
        return;
    };
    match (mode, stage) {
        (UiMode::Install, UiStage::Confirm) => {
            let desktop = is_checked(hwnd, IDC_DESKTOP);
            let launch = is_checked(hwnd, IDC_LAUNCH);
            let Some((install_dir, start_menu_dir, desktop_dir, uninstall_subkey)) =
                STATE.with(|s| {
                    let mut borrow = s.borrow_mut();
                    let Some(state) = borrow.as_mut() else {
                        return None;
                    };
                    state.desktop_shortcut = desktop;
                    state.launch = launch;
                    Some((
                        state.install_dir.clone(),
                        state.start_menu_dir.clone(),
                        state.desktop_dir.clone(),
                        state.uninstall_subkey.clone(),
                    ))
                })
            else {
                return;
            };
            let mut log = Vec::new();
            let request = InstallRequest {
                install_dir: &install_dir,
                start_menu_dir: Some(&start_menu_dir),
                desktop_dir: if desktop { Some(&desktop_dir) } else { None },
                uninstall_subkey: &uninstall_subkey,
            };
            match install(&request, &mut log) {
                Ok(()) => {
                    STATE.with(|s| {
                        if let Some(state) = s.borrow_mut().as_mut() {
                            state.stage = UiStage::Done;
                        }
                    });
                    set_text(hwnd, IDC_TITLE, &format!("{APP_NAME} is installed"));
                    let where_to = if desktop {
                        "the Start Menu or the Desktop shortcut"
                    } else {
                        "the Start Menu"
                    };
                    let body = format!(
                        "{APP_NAME} {APP_VERSION} is installed for this user.\n\n\
                         Start it from {where_to}, and remove it any time from Settings > Apps."
                    );
                    set_text(hwnd, IDC_BODY, &body);
                    hide(hwnd, IDC_PATH_CAPTION);
                    hide(hwnd, IDC_PATH);
                    hide(hwnd, IDC_DESKTOP);
                    hide(hwnd, IDCANCEL.0);
                    set_text(hwnd, IDOK.0, "Finish");
                }
                Err(error) => {
                    message(Some(hwnd), &error, APP_TITLE, MB_OK.0 | MB_ICONERROR.0);
                }
            }
        }
        (UiMode::Install, UiStage::Done) => {
            let launch = is_checked(hwnd, IDC_LAUNCH);
            let install_dir = STATE.with(|s| {
                s.borrow()
                    .as_ref()
                    .map(|state| state.install_dir.clone())
            });
            let _ = EndDialog(hwnd, ID_BUTTON_OK as isize);
            if launch {
                if let Some(dir) = install_dir {
                    launch_app(&dir);
                }
            }
        }
        (UiMode::Uninstall, UiStage::Confirm) => {
            let Some((install_dir, start_menu_dir, desktop_dir, uninstall_subkey)) =
                STATE.with(|s| {
                    s.borrow().as_ref().map(|state| {
                        (
                            state.install_dir.clone(),
                            state.start_menu_dir.clone(),
                            state.desktop_dir.clone(),
                            state.uninstall_subkey.clone(),
                        )
                    })
                })
            else {
                return;
            };
            let mut log = Vec::new();
            let request = UninstallRequest {
                install_dir: &install_dir,
                start_menu_dir: &start_menu_dir,
                desktop_dir: &desktop_dir,
                uninstall_subkey: &uninstall_subkey,
            };
            match uninstall(&request, &mut log) {
                Ok(()) => {
                    STATE.with(|s| {
                        if let Some(state) = s.borrow_mut().as_mut() {
                            state.uninstalled = true;
                        }
                    });
                    message(
                        Some(hwnd),
                        &format!(
                            "{APP_NAME} has been uninstalled.\n\nYour backups, profiles and \
                             macros in %LOCALAPPDATA%\\{APP_SUPPORT_DIR} were kept."
                        ),
                        APP_NAME,
                        MB_OK.0 | MB_ICONINFORMATION.0,
                    );
                    let _ = EndDialog(hwnd, ID_BUTTON_OK as isize);
                }
                Err(error) => {
                    message(Some(hwnd), &error, APP_NAME, MB_OK.0 | MB_ICONERROR.0);
                }
            }
        }
        (UiMode::Uninstall, UiStage::Done) => {
            let _ = EndDialog(hwnd, ID_BUTTON_OK as isize);
        }
    }
}

fn show_dialog(dialog_id: u16) -> bool {
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else {
            message(None, "Cannot load setup resources.", APP_TITLE, MB_OK.0 | MB_ICONERROR.0);
            return false;
        };
        DialogBoxParamW(
            Some(HINSTANCE(module.0)),
            PCWSTR::from_raw(dialog_id as usize as *const u16),
            None,
            Some(dialog_proc),
            LPARAM(0),
        );
    }
    true
}

fn launch_app(install_dir: &Path) {
    let exe = install_dir.join(APP_EXE);
    let _ = Command::new(&exe).current_dir(install_dir).spawn();
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

pub fn run() {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let silent_hint = raw_args
        .iter()
        .any(|arg| arg == "--silent" || arg.eq_ignore_ascii_case("/S") || arg.eq_ignore_ascii_case("/SILENT"));
    let opts = match parse_args(raw_args) {
        Ok(opts) => opts,
        Err(error) => {
            if silent_hint {
                let _ = write_log(None, &[], &Err(error));
            } else {
                message(None, &error, APP_TITLE, MB_OK.0 | MB_ICONERROR.0);
            }
            std::process::exit(2);
        }
    };

    // Needed for IShellLink (shortcuts) and SHGetKnownFolderPath.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let invoked_as_uninstaller = std::env::current_exe()
        .ok()
        .and_then(|path| path.file_name().map(|name| name.to_string_lossy().eq_ignore_ascii_case(UNINSTALL_EXE)))
        .unwrap_or(false);
    let uninstall_mode = opts.uninstall || invoked_as_uninstaller;

    let env = match resolve_env() {
        Ok(env) => env,
        Err(error) => fail(&opts, error),
    };

    if uninstall_mode {
        let install_dir = opts
            .install_dir
            .clone()
            .or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|path| path.parent().map(Path::to_path_buf))
            })
            .unwrap_or_default();
        run_uninstall(opts, env, install_dir);
    } else {
        let install_dir = opts
            .install_dir
            .clone()
            .unwrap_or_else(|| env.default_install_dir.clone());
        run_install(opts, env, install_dir);
    }
}

fn fail(opts: &Options, error: String) -> ! {
    if opts.silent {
        write_log(opts.log.as_deref(), &[], &Err(error));
    } else {
        message(None, &error, APP_TITLE, MB_OK.0 | MB_ICONERROR.0);
    }
    std::process::exit(1);
}

fn run_install(opts: Options, env: Env, install_dir: PathBuf) {
    if opts.silent {
        let mut log = Vec::new();
        let request = InstallRequest {
            install_dir: &install_dir,
            start_menu_dir: (!opts.no_start_menu).then_some(env.start_menu_dir.as_path()),
            desktop_dir: (!opts.no_desktop).then_some(env.desktop_dir.as_path()),
            uninstall_subkey: &env.uninstall_subkey,
        };
        let result = install(&request, &mut log);
        write_log(opts.log.as_deref(), &log, &result);
        // Silent installs do not launch the app unless `--launch` was passed;
        // the interactive dialog's Finish button launches when its checkbox is on.
        if result.is_ok() && opts.launch {
            launch_app(&install_dir);
        }
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }

    STATE.with(|s| {
        *s.borrow_mut() = Some(UiState {
            mode: UiMode::Install,
            stage: UiStage::Confirm,
            install_dir,
            start_menu_dir: env.start_menu_dir,
            desktop_dir: env.desktop_dir,
            uninstall_subkey: env.uninstall_subkey,
            desktop_shortcut: !opts.no_desktop,
            launch: opts.launch || !opts.no_launch,
            uninstalled: false,
        });
    });
    let _ = show_dialog(DIALOG_INSTALL);
    STATE.with(|s| *s.borrow_mut() = None);
}

fn run_uninstall(opts: Options, env: Env, install_dir: PathBuf) {
    let mut log = Vec::new();
    if opts.silent {
        let request = UninstallRequest {
            install_dir: &install_dir,
            start_menu_dir: &env.start_menu_dir,
            desktop_dir: &env.desktop_dir,
            uninstall_subkey: &env.uninstall_subkey,
        };
        let result = uninstall(&request, &mut log);
        if result.is_ok() {
            detach_and_remove_self(&install_dir, &mut log);
        }
        write_log(opts.log.as_deref(), &log, &result);
        std::process::exit(if result.is_ok() { 0 } else { 1 });
    }

    STATE.with(|s| {
        *s.borrow_mut() = Some(UiState {
            mode: UiMode::Uninstall,
            stage: UiStage::Confirm,
            install_dir: install_dir.clone(),
            start_menu_dir: env.start_menu_dir,
            desktop_dir: env.desktop_dir,
            uninstall_subkey: env.uninstall_subkey,
            desktop_shortcut: false,
            launch: false,
            uninstalled: false,
        });
    });
    let _ = show_dialog(DIALOG_UNINSTALL);
    let uninstalled = STATE.with(|s| {
        s.borrow_mut()
            .take()
            .map(|state| state.uninstalled)
            .unwrap_or(false)
    });
    if uninstalled {
        detach_and_remove_self(&install_dir, &mut log);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_args_reads_silent_install_and_uninstall_switches() {
        let install = parse_args([
            "--silent",
            "--dir",
            r"C:\Temp\M725 Test",
            "--no-desktop",
            "--log=C:\\Temp\\install.log",
        ])
        .unwrap();
        assert_eq!(
            install,
            Options {
                silent: true,
                uninstall: false,
                install_dir: Some(PathBuf::from(r"C:\Temp\M725 Test")),
                no_desktop: true,
                no_start_menu: false,
                no_launch: false,
                launch: false,
                log: Some(PathBuf::from(r"C:\Temp\install.log")),
            }
        );

        let uninstall = parse_args(["--uninstall", "/S", "--no-start-menu", "--no-launch"]).unwrap();
        assert!(uninstall.silent);
        assert!(uninstall.uninstall);
        assert!(uninstall.no_start_menu);
        assert!(uninstall.no_launch);
        assert!(!uninstall.launch);
        assert_eq!(uninstall.install_dir, None);
        assert_eq!(uninstall.log, None);

        let launching = parse_args(["--silent", "--launch"]).unwrap();
        assert!(launching.silent);
        assert!(launching.launch);
    }

    #[test]
    fn parse_args_rejects_unknown_or_incomplete_options() {
        assert_eq!(
            parse_args(["--bogus"]).unwrap_err(),
            "Unknown argument: --bogus"
        );
        assert_eq!(
            parse_args(["--dir"]).unwrap_err(),
            "--dir needs a value"
        );
        assert_eq!(
            parse_args(["--log="]).unwrap_err(),
            "--log needs a value"
        );
    }

    #[test]
    fn civil_from_days_matches_known_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        // 2024 is a leap year: 366 days later is 2025-01-01.
        assert_eq!(civil_from_days(19_723 + 366), (2025, 1, 1));
    }

    #[test]
    fn install_date_is_eight_digits_for_the_current_century() {
        let date = install_date();
        assert_eq!(date.len(), 8, "{date}");
        assert!(date.starts_with("20"), "{date}");
        assert!(date.chars().all(|c| c.is_ascii_digit()), "{date}");
    }

    #[test]
    fn wide_strings_are_nul_terminated() {
        let text = wstr("M725");
        assert_eq!(text, [b'M' as u16, b'7' as u16, b'2' as u16, b'5' as u16, 0]);
    }
}
