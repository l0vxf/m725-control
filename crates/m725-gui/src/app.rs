//! The native `eframe`/`egui` application shell for `m725-gui`.
//!
//! The UI thread never touches HID: it sends [`Command`]s to the worker
//! thread from `worker.rs` and renders either the read-only disconnected
//! state or a [`Draft`] built from the last snapshot. Apply and Restore/Load
//! send their write requests straight away; backups are only manual.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::OnceLock;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

use egui::accesskit::Role;
use egui::{
    pos2, vec2, Align, Align2, Color32, Context, CornerRadius, CursorIcon, FontId, Frame, Id, Key, Label,
    Layout, Margin, Order, Painter, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, WidgetInfo,
};
use m725_cli::{Backup, KeymapReadbackVerdict};
use m725_device::{LinkKind, Snapshot};
use m725_protocol::settings::{DPI_FORMULA_MIN, DPI_STEP, PRESET_COUNT};
use m725_protocol::{
    action_display, build_macro_payload, decode_key_action, decode_macro_ref,
    keyboard_key_by_name, macro_event_label, macro_ref_display, macro_release_short_label,
    sleep_options, validate_macro_event, BatteryReading, Debounce, FixedAction, KeyAction,
    KeyMapBlock, KeyboardKey, KeyboardModifiers, Macro, MacroEvent, MacroRelease, PollingRate,
    PowerState, SleepField, SleepOption, KEYBOARD_KEYS, KEYMAP_RECORDS, MACRO_EVENT_KEYBOARD,
    MACRO_EVENT_MOUSE,
};

use crate::backup_store::{
    self, entry_kind, format_size, format_stamp_key_display, BackupEntry,
};
use crate::icons::{self, Icon};
use crate::macro_store;
use crate::model::{self, ChangeArea, Draft};
use crate::motion;
use crate::profile_store::{self, ProfileEntry};
use crate::theme::{self, *};
use crate::widgets::{self, CalloutKind};
use crate::worker::{snapshot_after_apply, ApplyReport, ApplyRequest, Command, Event};

/// Width of the centered sheet column for headers and page bodies.
const CONTENT_WIDTH: f32 = 820.0;

/// Version shown in About, the sidebar footer and every page colophon.
pub const APP_VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));

/// About page copy: one description paragraph, the independence note and the
/// developer credit.
pub const ABOUT_DESCRIPTION: &str = "M725 Control is a focused configuration tool for the \
    Redragon M725-LIT over its USB cable or 2.4 GHz receiver. It reads the mouse's current \
    state first and writes only when you click Apply.";
pub const ABOUT_INDEPENDENCE: &str = "Independent, unofficial tool. Not affiliated with or \
    endorsed by Redragon.";
pub const ABOUT_DEVELOPER: &str = "mayzen";
pub const ABOUT_DEVELOPER_ROLE: &str = "Developer of M725 Control";

/// Hover copy for the sidebar resets: defaults are staged, only the theme
/// changes immediately, and saved files stay put.
const APP_DEFAULTS_HOVER: &str = "Load factory defaults for DPI presets, Performance and Buttons \
    as pending changes, and return the theme to Dark. Nothing is written to the mouse until \
    Apply. Saved profiles and backups are not changed.";

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Overview,
    Presets,
    Performance,
    Buttons,
    Macros,
    Backups,
    About,
}

impl Page {
    pub const ALL: [Page; 7] = [
        Page::Overview,
        Page::Presets,
        Page::Performance,
        Page::Buttons,
        Page::Macros,
        Page::Backups,
        Page::About,
    ];

    fn nav_label(self) -> &'static str {
        match self {
            Page::Overview => "Overview",
            Page::Presets => "DPI presets",
            Page::Performance => "Performance",
            Page::Buttons => "Buttons",
            Page::Macros => "Macros",
            Page::Backups => "Backups",
            Page::About => "About",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Page::Overview => "Overview",
            Page::Presets => "DPI presets",
            Page::Performance => "Performance",
            Page::Buttons => "Buttons",
            Page::Macros => "Macros",
            Page::Backups => "Backups",
            Page::About => "About",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Page::Overview => {
                "Your mouse at a glance. Open any page to change its settings."
            }
            Page::Presets => "Tune each DPI stage, choose the active one, and adjust its LED colour.",
            Page::Performance => "Choose how often the mouse reports to this PC.",
            Page::Buttons => "Reassign what each button does, then verify it by pressing the button.",
            Page::Macros => "Record, edit and assign mouse macros.",
            Page::Backups => "Saved snapshots of the mouse state, ready to restore.",
            Page::About => "Version and credits.",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Page::Overview => Icon::Home,
            Page::Presets => Icon::Layers,
            Page::Performance => Icon::Gauge,
            Page::Buttons => Icon::Mouse,
            Page::Macros => Icon::Macro,
            Page::Backups => Icon::Backups,
            Page::About => Icon::Info,
        }
    }

}

/// Static pages never touch the mouse: they render without a snapshot and
/// hide the device actions (`Read from mouse`, `Restore defaults`).
fn is_static_page(page: Page) -> bool {
    matches!(page, Page::About)
}

// ---------------------------------------------------------------------------
// Modals, toasts, developer scenarios
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum Modal {
    /// Confirm that reading reloads state and drops pending edits.
    ConfirmDiscardAndRead,
    /// Confirm writing a backup or profile straight to the mouse (replaces
    /// pending edits). `profile_name` is set when the source is a local profile.
    ConfirmRestore {
        path: PathBuf,
        file_name: String,
        profile_name: Option<String>,
    },
    /// Name and save the last read state as a local profile.
    SaveProfile,
    /// Rename one saved local profile in place.
    RenameProfile { path: PathBuf, name: String },
    /// Save a copy of one saved local profile under a new name.
    CopyProfile { path: PathBuf, name: String },
    /// Confirm replacing one saved profile with factory defaults.
    ConfirmResetProfile { path: PathBuf, name: String },
    /// Export one saved profile to a JSON file.
    ExportProfile { path: PathBuf, name: String },
    /// Import a JSON profile file into the local profiles folder.
    ImportProfile,
    /// Confirm deleting one saved local profile.
    ConfirmDeleteProfile { path: PathBuf, name: String },
    /// Confirm deleting one saved backup file.
    ConfirmDeleteBackup { path: PathBuf, file_name: String },
    /// Confirm deleting one local macro (resets assigned buttons in the draft).
    ConfirmDeleteMacro { index: usize },
    /// Export one local macro to a `.mac` file.
    ExportMacro { index: usize },
    /// Import a `.mac` file into the local library.
    ImportMacro,
    /// The editor has unsaved edits; ask before switching selection or
    /// starting an import.
    UnsavedMacroEditor { next: MacroTransition },
    /// In-window macro recorder (no OS hook).
    Recorder,
}

/// What to do after the unsaved-editor prompt is resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
enum MacroTransition {
    Select(MacroSelection),
    Import,
}

/// Target selection in the macro editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MacroSelection {
    Existing(usize),
    New,
}

/// Step-editor row reordering actions collected during one frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MacroRowAction {
    Top,
    Up,
    Down,
    Bottom,
    Delete,
}

/// Live state of the in-window macro recorder.
#[derive(Debug, Clone)]
struct RecorderState {
    started: Instant,
    /// Offset added to the measured elapsed time (used by demo scenarios).
    base_elapsed_ms: f64,
    /// Elapsed milliseconds at which the previous captured event landed.
    last_event_elapsed_ms: f64,
    events: Vec<MacroEvent>,
    ignored_hint: Option<String>,
    cap_reached: bool,
    /// Capture area drawn last frame; pointer presses inside it are recorded.
    capture_rect: Option<Rect>,
    /// Mouse buttons whose press inside the capture area was recorded, so the
    /// matching release is recorded even if the pointer moved outside.
    mouse_down: [bool; 3],
}

#[derive(Debug, Clone)]
struct Toast {
    serial: u64,
    kind: CalloutKind,
    title: String,
    lines: Vec<String>,
    /// Complete notes shown on hover for compact applied confirmations.
    detail: Vec<String>,
    expires: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scenario {
    Overview,
    OverviewMacro,
    Presets,
    PresetsDirty,
    PresetsExtended,
    Buttons,
    ButtonsExtended,
    Macros,
    MacrosEmpty,
    MacrosEditor,
    MacrosButtons,
    MacrosRecorder,
    Performance,
    PerformanceDirty,
    Backups,
    Toast,
    ToastSuccess,
    ConfirmRead,
    ConfirmRestore,
    ProfileSave,
    RenameProfile,
    CopyProfile,
    ConfirmResetProfile,
    ExportProfile,
    ImportProfile,
    ConfirmDeleteProfile,
    ConfirmDeleteBackup,
    About,
    Error,
}

impl Scenario {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "overview" => Some(Self::Overview),
            "overview-macro" => Some(Self::OverviewMacro),
            "presets" => Some(Self::Presets),
            "presets-dirty" => Some(Self::PresetsDirty),
            "presets-extended" | "experimental" => Some(Self::PresetsExtended),
            "buttons" => Some(Self::Buttons),
            "buttons-extended" => Some(Self::ButtonsExtended),
            "macros" => Some(Self::Macros),
            "macros-empty" => Some(Self::MacrosEmpty),
            "macros-editor" => Some(Self::MacrosEditor),
            "macros-buttons" => Some(Self::MacrosButtons),
            "macros-recorder" => Some(Self::MacrosRecorder),
            "performance" => Some(Self::Performance),
            "performance-dirty" => Some(Self::PerformanceDirty),
            "backups" => Some(Self::Backups),
            "toast" => Some(Self::Toast),
            "toast-success" => Some(Self::ToastSuccess),
            "confirm-read" => Some(Self::ConfirmRead),
            "confirm-restore" => Some(Self::ConfirmRestore),
            "profile-save" => Some(Self::ProfileSave),
            "rename-profile" => Some(Self::RenameProfile),
            "copy-profile" => Some(Self::CopyProfile),
            "confirm-reset-profile" => Some(Self::ConfirmResetProfile),
            "export-profile" => Some(Self::ExportProfile),
            "import-profile" => Some(Self::ImportProfile),
            "confirm-delete-profile" => Some(Self::ConfirmDeleteProfile),
            "confirm-delete-backup" => Some(Self::ConfirmDeleteBackup),
            "about" => Some(Self::About),
            "error" => Some(Self::Error),
            _ => None,
        }
    }
}

/// Human-readable connection type for the connected pill and sidebar status.
pub fn link_label(kind: LinkKind) -> &'static str {
    match kind {
        LinkKind::Wired => "USB cable",
        LinkKind::Receiver => "2.4 GHz receiver",
    }
}

/// Overview hero pill text for the current connection, or the neutral label
/// when no link has been reported yet.
pub fn connected_pill_text(kind: Option<LinkKind>) -> String {
    match kind {
        Some(kind) => format!("Connected · {}", link_label(kind)),
        None => "Mouse connected".into(),
    }
}

/// Last battery poll shown by the Overview chip, or why it is unavailable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatteryUi {
    Reading(BatteryReading),
    Unavailable(String),
}

/// Short chip text: `98%`, `98% · charging`, `100% · fully charged`, or `—`.
pub fn battery_chip_text(battery: &BatteryUi) -> String {
    match battery {
        BatteryUi::Reading(reading) => match reading.power {
            PowerState::NotCharging => format!("{}%", reading.percent),
            PowerState::Charging => format!("{}% · charging", reading.percent),
            PowerState::FullyCharged => format!("{}% · fully charged", reading.percent),
        },
        BatteryUi::Unavailable(_) => "—".into(),
    }
}

/// Long form for the hero tooltip and accessible label.
pub fn battery_tooltip(battery: &BatteryUi) -> String {
    match battery {
        BatteryUi::Reading(reading) => {
            format!("Battery {}%, {}", reading.percent, reading.power.label())
        }
        BatteryUi::Unavailable(reason) => format!("Battery level unavailable: {reason}"),
    }
}

/// Charge-level fill for the battery icon; `None` leaves the body empty.
pub fn battery_fill_percent(battery: &BatteryUi) -> Option<u8> {
    match battery {
        BatteryUi::Reading(reading) => Some(reading.percent.min(100)),
        BatteryUi::Unavailable(_) => None,
    }
}

/// Adopt the link reported by a freshly opened session. A different link
/// drops the previous link's battery reading so a failed command (or a poll
/// still in flight) can never show it under the new connection.
fn adopt_link(link: &mut Option<LinkKind>, battery: &mut Option<BatteryUi>, kind: LinkKind) {
    if *link != Some(kind) {
        *battery = None;
    }
    *link = Some(kind);
}

/// Overview battery chip geometry: larger than the inline 16 px glyph set so
/// the charge level is readable at a glance in the hero card.
pub const BATTERY_CHIP_HEIGHT: f32 = 32.0;
const BATTERY_ICON_SIZE: f32 = 22.0;
const BATTERY_ICON_STROKE: f32 = 2.0;
const BATTERY_CHIP_PAD_X: f32 = 12.0;
const BATTERY_ICON_GAP: f32 = 8.0;

fn battery_chip_width(text_width: f32) -> f32 {
    BATTERY_CHIP_PAD_X + BATTERY_ICON_SIZE + BATTERY_ICON_GAP + text_width + BATTERY_CHIP_PAD_X
}

/// Charge accent for the battery glyph/bolt: error at or below 15%, warning
/// at or below 30%, success otherwise; unavailable readings stay muted.
pub fn battery_charge_color(battery: &BatteryUi) -> Color32 {
    match battery {
        BatteryUi::Reading(reading) => match reading.percent {
            0..=15 => ERROR(),
            16..=30 => WARNING(),
            _ => SUCCESS(),
        },
        BatteryUi::Unavailable(_) => TEXT_MUTED(),
    }
}

/// Chip label that fits in `available_width`: the full text, the percent-only
/// fallback, or `None` when even that does not fit.
fn battery_chip_label(
    battery: &BatteryUi,
    available_width: f32,
    measure: &dyn Fn(&str) -> f32,
) -> Option<String> {
    let chip_width = |text: &str| battery_chip_width(measure(text));
    let full = battery_chip_text(battery);
    if chip_width(&full) <= available_width {
        return Some(full);
    }
    let short = match battery {
        BatteryUi::Reading(reading) => format!("{}%", reading.percent),
        BatteryUi::Unavailable(_) => "—".into(),
    };
    if short != full && chip_width(&short) <= available_width {
        return Some(short);
    }
    None
}

/// Compact chips drop the charging suffix; swap the battery glyph for a bolt
/// so the charging state stays visible without widening the chip.
fn battery_chip_uses_bolt(battery: &BatteryUi, label: &str) -> bool {
    matches!(battery, BatteryUi::Reading(reading) if reading.power == PowerState::Charging)
        && label != battery_chip_text(battery)
}

/// The battery tooltip appears only while the pointer is over the painted
/// chip (the hero card's accessible label still carries the full state).
fn pointer_over_chip(chip: Option<Rect>, pointer: Option<Pos2>) -> bool {
    matches!((chip, pointer), (Some(chip), Some(pointer)) if chip.contains(pointer))
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

pub struct App {
    cmd_tx: Sender<Command>,
    evt_rx: Receiver<Event>,
    _worker: JoinHandle<()>,
    backups_dir: PathBuf,
    profiles_dir: PathBuf,
    demo_mode: bool,
    /// Light / Dark / System preference (remembered across launches).
    theme_mode: ThemeMode,
    /// Effective palette in use right now; follows the OS while `System`.
    appearance: egui::Theme,

    snapshot: Option<Snapshot>,
    draft: Option<Draft>,
    page: Page,
    /// Link reported by the last successful connect (`USB cable` or receiver).
    link: Option<LinkKind>,
    /// Last battery poll result for the Overview chip.
    battery: Option<BatteryUi>,
    /// A battery event is still expected after the latest `Link`; keeps the
    /// UI repainting until it arrives (the battery poll runs after the result).
    battery_pending: bool,

    busy: Option<String>,
    load_error: Option<String>,
    inline_error: Option<String>,
    modal: Option<Modal>,
    modal_error: Option<String>,
    pending_request: Option<ApplyRequest>,
    toast: Option<Toast>,
    toast_serial: u64,

    backups: Vec<BackupEntry>,
    backups_error: Option<String>,

    profiles: Vec<ProfileEntry>,
    profiles_error: Option<String>,
    selected_profile: Option<String>,
    profile_name_input: String,
    export_path_input: String,
    import_path_input: String,
    import_name_input: String,

    // Local macro library + editor. The library is local data bound to no
    // hardware; `applied_library` is the list as of load / last upload.
    macros_dir: PathBuf,
    macros: Vec<Macro>,
    applied_library: Vec<Macro>,
    macros_error: Option<String>,
    selected_macro: Option<usize>,
    editor_new: bool,
    editor_name: String,
    editor_events: Vec<MacroEvent>,
    editor_selected_row: Option<usize>,
    recorder: Option<RecorderState>,

    // Developer automation for screenshots; inert unless the env vars are set.
    scenario: Option<Scenario>,
    scenario_applied: bool,
    scenario_applied_at: Option<Instant>,
    script_frames: u32,
    screenshot_path: Option<PathBuf>,
    screenshot_requested: bool,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        cmd_tx: Sender<Command>,
        evt_rx: Receiver<Event>,
        worker: JoinHandle<()>,
    ) -> Self {
        let egui_ctx = &cc.egui_ctx;
        crate::theme::init(egui_ctx);
        // Developer-only capture hook: match main.rs's window growth so the
        // same logical layout renders at 1.5x physical pixels. Unset = 1.0.
        let zoom_factor = std::env::var("M725_GUI_SCALE")
            .ok()
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|s| (0.5..=3.0).contains(s))
            .unwrap_or(1.0);
        if (zoom_factor - 1.0).abs() > f32::EPSILON {
            egui_ctx.set_zoom_factor(zoom_factor);
        }
        // Developer override for captures; otherwise the remembered choice,
        // defaulting to Dark.
        let theme_mode = std::env::var("M725_GUI_THEME")
            .ok()
            .and_then(|v| ThemeMode::parse(&v))
            .unwrap_or_else(theme::load_mode);
        let appearance = theme::apply_mode(egui_ctx, theme_mode);

        let demo_mode = std::env::var("M725_GUI_DEMO")
            .map(|v| !v.is_empty() && v != "0")
            .unwrap_or(false);
        let scenario = std::env::var("M725_GUI_SCENARIO")
            .ok()
            .and_then(|v| Scenario::parse(&v));
        let screenshot_path = std::env::var_os("M725_GUI_SCREENSHOT").map(PathBuf::from);

        let mut app = Self {
            cmd_tx,
            evt_rx,
            _worker: worker,
            backups_dir: backup_store::backups_dir(),
            profiles_dir: profile_store::profiles_dir(),
            demo_mode,
            theme_mode,
            appearance,
            snapshot: None,
            draft: None,
            page: Page::Overview,
            link: None,
            battery: None,
            battery_pending: false,
            busy: Some("Reading from mouse...".into()),
            load_error: None,
            inline_error: None,
            modal: None,
            modal_error: None,
            pending_request: None,
            toast: None,
            toast_serial: 0,
            backups: Vec::new(),
            backups_error: None,
            profiles: Vec::new(),
            profiles_error: None,
            selected_profile: None,
            profile_name_input: String::new(),
            export_path_input: String::new(),
            import_path_input: String::new(),
            import_name_input: String::new(),
            macros_dir: macro_store::macros_dir(),
            macros: Vec::new(),
            applied_library: Vec::new(),
            macros_error: None,
            selected_macro: None,
            editor_new: false,
            editor_name: String::new(),
            editor_events: Vec::new(),
            editor_selected_row: None,
            recorder: None,
            scenario,
            scenario_applied: false,
            scenario_applied_at: None,
            script_frames: 0,
            screenshot_path,
            screenshot_requested: false,
        };
        app.reload_backups();
        app.reload_profiles();
        app.reload_macros();
        let _ = app.cmd_tx.send(Command::Refresh);
        app
    }

    // ---- data helpers ---------------------------------------------------

    /// Switch the appearance live and remember the choice in `ui-settings.txt`.
    /// The theme is a view preference only; it never touches the mouse.
    fn set_theme_mode(&mut self, ctx: &Context, mode: ThemeMode) {
        self.theme_mode = mode;
        self.appearance = theme::apply_mode(ctx, mode);
        let _ = theme::save_mode(mode);
    }

    fn reload_backups(&mut self) {
        match backup_store::list_backups(&self.backups_dir) {
            Ok(entries) => {
                self.backups = entries;
                self.backups_error = None;
            }
            Err(e) => {
                self.backups.clear();
                self.backups_error = Some(e);
            }
        }
    }

    fn reload_profiles(&mut self) {
        match profile_store::list_profiles(&self.profiles_dir) {
            Ok(entries) => {
                self.profiles = entries;
                self.profiles_error = None;
            }
            Err(e) => {
                self.profiles.clear();
                self.profiles_error = Some(e);
            }
        }
    }

    // ---- local macro library + editor -----------------------------------

    /// Load the local macro library from disk. A missing file is an empty
    /// library; a corrupt or unsupported file leaves the library empty, shows
    /// the error, and disables macro editing until the file is fixed.
    fn reload_macros(&mut self) {
        match macro_store::load_library(&self.macros_dir) {
            Ok(loaded) => {
                let list = loaded.unwrap_or_default();
                self.macros = list.clone();
                self.applied_library = list;
                self.macros_error = None;
                self.sync_editor_after_library_change(None);
            }
            Err(e) => {
                self.macros.clear();
                self.applied_library.clear();
                self.macros_error = Some(e);
                self.clear_editor();
            }
        }
    }

    fn clear_editor(&mut self) {
        self.selected_macro = None;
        self.editor_new = false;
        self.editor_name.clear();
        self.editor_events.clear();
        self.editor_selected_row = None;
    }

    fn load_editor_from_selection(&mut self) {
        let Some(index) = self.selected_macro else {
            return;
        };
        let Some(entry) = self.macros.get(index).cloned() else {
            return;
        };
        self.editor_new = false;
        self.editor_name = entry.name;
        self.editor_events = entry.events;
        self.editor_selected_row = if self.editor_events.is_empty() {
            None
        } else {
            Some(0)
        };
    }

    /// Reload the editor after the library changed (load, delete, discard),
    /// keeping `preferred` when still valid.
    fn sync_editor_after_library_change(&mut self, preferred: Option<usize>) {
        if self.macros.is_empty() {
            self.clear_editor();
            return;
        }
        let target = preferred
            .filter(|&index| index < self.macros.len())
            .or_else(|| {
                self.selected_macro
                    .filter(|&index| index < self.macros.len())
            })
            .unwrap_or(0);
        self.selected_macro = Some(target);
        self.load_editor_from_selection();
    }

    fn editor_exists(&self) -> bool {
        self.editor_new
            || self
                .selected_macro
                .map(|index| index < self.macros.len())
                .unwrap_or(false)
    }

    /// True when the editor holds edits not yet saved into the library. A
    /// brand-new unsaved macro always counts as unsaved.
    fn editor_dirty(&self) -> bool {
        if self.editor_new {
            return true;
        }
        let Some(index) = self.selected_macro else {
            return false;
        };
        let Some(saved) = self.macros.get(index) else {
            return false;
        };
        self.editor_name != saved.name || self.editor_events != saved.events
    }

    fn editor_name_validation(&self) -> Result<String, String> {
        let renaming = if self.editor_new {
            None
        } else {
            self.selected_macro
        };
        macro_store::validate_macro_name(&self.editor_name, &self.macros, renaming)
    }

    /// Switch the editor to `next`, asking Save / Discard / Cancel first when
    /// the editor has unsaved edits.
    fn request_macro_selection(&mut self, next: MacroSelection) {
        if self.macros_error.is_some() || self.busy.is_some() {
            return;
        }
        if self.editor_dirty() {
            self.modal_error = None;
            self.modal = Some(Modal::UnsavedMacroEditor {
                next: MacroTransition::Select(next),
            });
        } else {
            self.select_macro_now(next);
        }
    }

    /// Switch selection without asking (edits already resolved or discarded).
    fn select_macro_now(&mut self, next: MacroSelection) {
        match next {
            MacroSelection::Existing(index) if index < self.macros.len() => {
                self.editor_new = false;
                self.selected_macro = Some(index);
                self.load_editor_from_selection();
                self.inline_error = None;
            }
            MacroSelection::New => {
                self.editor_new = true;
                self.selected_macro = None;
                self.editor_name = macro_store::suggest_macro_name(&self.macros);
                self.editor_events.clear();
                self.editor_selected_row = None;
                self.inline_error = None;
            }
            _ => {
                self.clear_editor();
            }
        }
    }

    fn open_import_macro_modal(&mut self) {
        self.import_path_input.clear();
        self.modal_error = None;
        self.modal = Some(Modal::ImportMacro);
    }

    fn run_macro_transition(&mut self, next: MacroTransition) {
        self.modal = None;
        self.modal_error = None;
        match next {
            MacroTransition::Select(selection) => self.select_macro_now(selection),
            MacroTransition::Import => self.open_import_macro_modal(),
        }
    }

    /// Commit the editor draft to the local library (atomic save). Local
    /// only: nothing is sent to the mouse until Apply.
    fn save_editor_macro(&mut self) -> Result<(), String> {
        if self.macros_error.is_some() {
            return Err(
                "The macro library could not be loaded. Fix or remove macros.json first.".into(),
            );
        }
        let renaming = if self.editor_new {
            None
        } else {
            self.selected_macro
        };
        let name = macro_store::validate_macro_name(&self.editor_name, &self.macros, renaming)?;
        if self.editor_events.is_empty() {
            return Err("Add at least one step before saving the macro.".into());
        }
        for (index, event) in self.editor_events.iter().enumerate() {
            validate_macro_event(event)
                .map_err(|e| format!("Step {} is not valid: {e}", index + 1))?;
        }
        let mut next = self.macros.clone();
        let index = if self.editor_new {
            if next.len() >= macro_store::MACRO_MAX_COUNT {
                return Err(format!(
                    "The library already has {} macros; delete one before adding another.",
                    macro_store::MACRO_MAX_COUNT
                ));
            }
            let guid = macro_store::fresh_guid(&next, SystemTime::now());
            next.push(Macro {
                guid,
                name: name.clone(),
                events: self.editor_events.clone(),
            });
            next.len() - 1
        } else {
            let Some(index) = self.selected_macro.filter(|&i| i < next.len()) else {
                return Err("No macro is selected.".into());
            };
            next[index].name = name.clone();
            next[index].events = self.editor_events.clone();
            index
        };
        build_macro_payload(&next)
            .map_err(|e| format!("The macro list cannot be uploaded: {e}"))?;
        macro_store::save_library(&self.macros_dir, &next)?;
        self.macros = next;
        self.macros_error = None;
        self.editor_new = false;
        self.selected_macro = Some(index);
        self.editor_name = self.macros[index].name.clone();
        self.editor_events = self.macros[index].events.clone();
        if let Some(row) = self.editor_selected_row {
            if row >= self.editor_events.len() {
                self.editor_selected_row = self.editor_events.len().checked_sub(1);
            }
        }
        self.inline_error = None;
        self.push_toast(
            CalloutKind::Success,
            "Macro saved",
            vec![format!(
                "{} - {} steps. Stored locally; the mouse is not changed until you click Apply.",
                self.macros[index].name,
                self.editor_events.len()
            )],
        );
        Ok(())
    }

    /// Drop editor edits back to the saved macro; for a brand-new unsaved
    /// macro this cancels the new draft and returns to the stored list.
    fn revert_editor_macro(&mut self) {
        self.inline_error = None;
        if self.editor_new || self.selected_macro.is_none() {
            self.sync_editor_after_library_change(None);
        } else {
            self.load_editor_from_selection();
        }
    }

    /// Delete macro `index` from the local library, then reset every button
    /// that referenced it to that record's factory default and shift higher
    /// macro references down by one in the pending key-map draft. Writes only
    /// the library file; the mouse is written via Apply.
    fn delete_macro_at(&mut self, index: usize) -> Result<usize, String> {
        if self.macros_error.is_some() {
            return Err(
                "The macro library could not be loaded. Fix or remove macros.json first.".into(),
            );
        }
        let Some(removed) = self.macros.get(index).cloned() else {
            return Err("The macro no longer exists.".into());
        };
        let mut next = self.macros.clone();
        next.remove(index);
        macro_store::save_library(&self.macros_dir, &next)?;
        self.macros = next;
        self.macros_error = None;
        let reset = self
            .draft
            .as_mut()
            .map(|draft| draft.apply_macro_deleted(index))
            .unwrap_or(0);
        let preferred = if self.macros.is_empty() {
            None
        } else {
            match self.selected_macro {
                Some(selected) if selected > index => Some(selected - 1),
                Some(selected) if selected == index => {
                    Some(index.min(self.macros.len() - 1))
                }
                Some(selected) => Some(selected.min(self.macros.len() - 1)),
                None => Some(0),
            }
        };
        self.editor_new = false;
        self.sync_editor_after_library_change(preferred);
        self.inline_error = None;
        let mut lines = vec![format!("Removed {}.", removed.name)];
        if reset > 0 {
            lines.push(format!(
                "{reset} button{} reset to default actions in the pending key map. Click Apply to write them to the mouse.",
                if reset == 1 { "" } else { "s" }
            ));
        }
        if self.macros.is_empty() {
            lines.push("The library is now empty; no macro list is uploaded.".into());
        }
        self.push_toast(CalloutKind::Success, "Macro deleted", lines);
        Ok(reset)
    }

    fn confirm_export_macro(&mut self, index: usize) -> bool {
        let Some(entry) = self.macros.get(index).cloned() else {
            self.modal_error = Some("The macro no longer exists.".into());
            return false;
        };
        let destination = PathBuf::from(self.export_path_input.trim());
        match macro_store::write_export_file(&destination, &entry) {
            Ok(()) => {
                self.modal = None;
                self.modal_error = None;
                self.export_path_input.clear();
                self.inline_error = None;
                self.push_toast(
                    CalloutKind::Success,
                    "Macro exported",
                    vec![format!("{} → {}", entry.name, destination.display())],
                );
                true
            }
            Err(e) => {
                self.modal_error = Some(e);
                false
            }
        }
    }

    fn confirm_import_macro(&mut self) -> bool {
        let raw = self.import_path_input.trim();
        if raw.is_empty() {
            self.modal_error = Some("Enter the path of the .mac file to import.".into());
            return false;
        }
        let source = PathBuf::from(raw);
        let mut next = self.macros.clone();
        let result = macro_store::import_macro_file(&mut next, &source, SystemTime::now()).and_then(
            |(index, entry)| {
                macro_store::save_library(&self.macros_dir, &next)?;
                Ok((index, entry))
            },
        );
        match result {
            Ok((index, entry)) => {
                self.macros = next;
                self.macros_error = None;
                self.editor_new = false;
                self.selected_macro = Some(index);
                self.load_editor_from_selection();
                self.modal = None;
                self.modal_error = None;
                self.import_path_input.clear();
                self.inline_error = None;
                self.push_toast(
                    CalloutKind::Success,
                    "Macro imported",
                    vec![format!(
                        "{} - {}",
                        entry.name,
                        macro_store::step_count_label(&entry)
                    )],
                );
                true
            }
            Err(e) => {
                self.modal_error = Some(e);
                false
            }
        }
    }

    /// True when the whole library has changed since the last load/upload and
    /// the pending key map contains at least one valid macro reference.
    fn macro_upload_pending(&self) -> bool {
        if self.macros_error.is_some() {
            return false;
        }
        let Some(draft) = self.draft.as_ref() else {
            return false;
        };
        draft.macro_upload_pending(&self.macros, &self.applied_library)
    }

    /// True when there is anything for Apply to send.
    fn pending_edits(&self) -> bool {
        self.macro_upload_pending()
            || self
                .draft
                .as_ref()
                .map(|d| d.has_pending())
                .unwrap_or(false)
    }

    /// Pending-change count shown in the action bar: draft changes plus one
    /// `Macro list upload` item when a macro upload is pending.
    fn pending_change_count(&self) -> usize {
        let draft_changes = self
            .draft
            .as_ref()
            .map(|d| d.review_with_library(&self.macros).changes.len())
            .unwrap_or(0);
        draft_changes + usize::from(self.macro_upload_pending())
    }

    fn discard_pending_changes(&mut self) {
        let macro_pending = self.macro_upload_pending();
        if let Some(draft) = self.draft.as_mut() {
            draft.discard();
        }
        self.inline_error = None;
        self.selected_profile = None;
        if macro_pending {
            let restored = self.applied_library.clone();
            match macro_store::save_library(&self.macros_dir, &restored) {
                Ok(()) => {
                    self.macros = restored;
                    self.macros_error = None;
                    self.editor_new = false;
                    self.sync_editor_after_library_change(None);
                }
                Err(e) => {
                    self.inline_error =
                        Some(format!("Could not restore the macro library: {e}"));
                }
            }
        }
    }

    fn begin_macro_recording(&mut self) {
        if self.busy.is_some() || self.macros_error.is_some() || !self.editor_exists() {
            return;
        }
        self.recorder = Some(RecorderState {
            started: Instant::now(),
            base_elapsed_ms: 0.0,
            last_event_elapsed_ms: 0.0,
            events: Vec::new(),
            ignored_hint: None,
            cap_reached: false,
            capture_rect: None,
            mouse_down: [false; 3],
        });
        self.modal_error = None;
        self.modal = Some(Modal::Recorder);
    }

    /// Seed a small demo library (confirmed keys/mouse buttons only) when the
    /// data folder has no library yet; used by demo screenshot scenarios.
    fn seed_demo_macros(&mut self) {
        if !self.demo_mode || self.macros_error.is_some() {
            return;
        }
        if !self.macros.is_empty() || macro_store::library_file_exists(&self.macros_dir) {
            if self.selected_macro.is_none() && !self.macros.is_empty() {
                self.sync_editor_after_library_change(None);
            }
            return;
        }
        let now = SystemTime::now();
        let mut lib = Vec::new();
        lib.push(Macro {
            guid: macro_store::fresh_guid(&lib, now),
            name: "macro_1".into(),
            events: vec![
                MacroEvent::key(453, 0x04, true),
                MacroEvent::key(0, 0x04, false),
                MacroEvent::key(125, 0x05, true),
                MacroEvent::key(1031, 0x05, false),
            ],
        });
        lib.push(Macro {
            guid: macro_store::fresh_guid(&lib, now),
            name: "macro_2".into(),
            events: vec![
                MacroEvent::mouse(209, 1, true),
                MacroEvent::mouse(96, 1, false),
                MacroEvent::key(120, 0x06, true),
                MacroEvent::key(0, 0x06, false),
            ],
        });
        if macro_store::save_library(&self.macros_dir, &lib).is_ok() {
            self.macros = lib.clone();
            self.applied_library = lib;
            self.macros_error = None;
            self.editor_new = false;
            self.sync_editor_after_library_change(Some(0));
        }
    }

    fn push_toast(&mut self, kind: CalloutKind, title: impl Into<String>, lines: Vec<String>) {
        self.push_toast_with_detail(kind, title, lines, Vec::new());
    }

    fn push_toast_with_detail(
        &mut self,
        kind: CalloutKind,
        title: impl Into<String>,
        lines: Vec<String>,
        detail: Vec<String>,
    ) {
        let ttl = if kind == CalloutKind::Warning {
            Duration::from_secs(9)
        } else {
            Duration::from_secs(6)
        };
        self.toast_serial = self.toast_serial.wrapping_add(1);
        self.toast = Some(Toast {
            serial: self.toast_serial,
            kind,
            title: title.into(),
            lines,
            detail,
            expires: Instant::now() + ttl,
        });
    }

    /// Adopt a fresh device snapshot and start a clean draft from it.
    fn adopt_snapshot(&mut self, snapshot: Snapshot) {
        let draft = Draft::new(&snapshot);
        self.snapshot = Some(snapshot);
        self.draft = Some(draft);
        self.selected_profile = None;
    }

    fn start_refresh(&mut self) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some("Reading from mouse...".into());
        self.modal_error = None;
        self.inline_error = None;
        if self.cmd_tx.send(Command::Refresh).is_err() {
            self.busy = None;
            self.load_error = Some("The device worker stopped unexpectedly.".into());
        }
    }

    fn request_refresh(&mut self) {
        if self.busy.is_some() {
            return;
        }
        let pending = self.pending_edits();
        if pending {
            self.modal_error = None;
            self.modal = Some(Modal::ConfirmDiscardAndRead);
        } else {
            self.start_refresh();
        }
    }

    fn save_manual_backup(&mut self) {
        if self.busy.is_some() {
            return;
        }
        let Some(snapshot) = self.snapshot.clone() else {
            return;
        };
        let backup = Backup::from_snapshot(&snapshot);
        match backup_store::save_backup(&self.backups_dir, &backup, SystemTime::now()) {
            Ok(path) => {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.reload_backups();
                self.push_toast(
                    CalloutKind::Success,
                    "Backup saved",
                    vec![format!("{name} · {}", backup_store::summarize_backup(&backup))],
                );
            }
            Err(e) => self.push_toast(CalloutKind::Error, "Could not save backup", vec![e]),
        }
    }

    /// Replace the draft with a restore draft and send it to the mouse
    /// immediately. Nothing waits in a review dialog.
    fn start_restore(&mut self, backup: &Backup, label: String, profile_name: Option<String>) {
        if self.busy.is_some() {
            return;
        }
        let Some(snapshot) = self.snapshot.clone() else {
            return;
        };
        let draft = Draft::from_backup(&snapshot, backup, label);
        // Restoring/loading writes the backup's key map; any macro code in it
        // follows the same Apply rules (refuse unresolved, upload the list
        // when valid references exist).
        let macro_upload = match draft.plan_macro_upload(&self.macros, &self.applied_library) {
            Ok(upload) => upload,
            Err(e) => {
                self.modal_error = Some(e);
                return;
            }
        };
        let request = ApplyRequest {
            settings: draft.settings_target().cloned(),
            keymap: draft.keymap_target().cloned(),
            previous_keymap: draft.previous_keymap().clone(),
            macro_upload,
        };
        self.draft = Some(draft);
        self.inline_error = None;
        self.modal = None;
        self.modal_error = None;
        self.selected_profile = profile_name;
        self.send_apply(request);
    }

    /// Load a backup and write it straight to the mouse. Leaves the current
    /// modal open with `modal_error` set when the file is bad.
    fn begin_restore(&mut self, path: PathBuf, file_name: String) {
        if self.busy.is_some() || self.snapshot.is_none() {
            return;
        }
        match backup_store::read_backup(&path) {
            Ok(backup) => self.start_restore(&backup, file_name, None),
            Err(e) => {
                self.modal_error = Some(e);
            }
        }
    }

    /// Load a saved local profile and write it straight to the mouse. Leaves
    /// the current modal open with `modal_error` set when the file is bad.
    fn begin_restore_profile(&mut self, path: PathBuf, _name: String) {
        if self.busy.is_some() || self.snapshot.is_none() {
            return;
        }
        match profile_store::read_profile(&path) {
            Ok((backup, display_name)) => {
                let label = profile_restore_label(&display_name);
                self.start_restore(&backup, label, Some(display_name));
            }
            Err(e) => {
                self.modal_error = Some(e);
            }
        }
    }

    /// Ask before replacing pending edits, then load a profile and write it.
    fn request_load_profile(&mut self, path: PathBuf, name: String) {
        if self.busy.is_some() {
            return;
        }
        let pending = self.pending_edits();
        self.modal_error = None;
        if pending {
            self.modal = Some(Modal::ConfirmRestore {
                path,
                file_name: profile_restore_label(&name),
                profile_name: Some(name),
            });
        } else {
            self.begin_restore_profile(path, name);
            if let Some(err) = self.modal_error.take() {
                self.push_toast(CalloutKind::Error, "Could not load profile", vec![err]);
            }
        }
    }

    fn request_delete_profile(&mut self, path: PathBuf, name: String) {
        if self.busy.is_some() {
            return;
        }
        self.modal_error = None;
        self.modal = Some(Modal::ConfirmDeleteProfile { path, name });
    }

    fn request_delete_backup(&mut self, path: PathBuf, file_name: String) {
        if self.busy.is_some() {
            return;
        }
        self.modal_error = None;
        self.modal = Some(Modal::ConfirmDeleteBackup { path, file_name });
    }

    /// Ask for a new name for one saved profile; nothing is written until confirmed.
    fn request_rename_profile(&mut self, path: PathBuf, name: String) {
        if self.busy.is_some() {
            return;
        }
        self.profile_name_input = name.clone();
        self.modal_error = None;
        self.modal = Some(Modal::RenameProfile { path, name });
    }

    /// Ask for the name of a copy of one saved profile.
    fn request_copy_profile(&mut self, path: PathBuf, name: String) {
        if self.busy.is_some() {
            return;
        }
        self.profile_name_input = copy_name_suggestion(&name);
        self.modal_error = None;
        self.modal = Some(Modal::CopyProfile { path, name });
    }

    /// Ask before replacing a saved profile with factory defaults.
    fn request_reset_profile(&mut self, path: PathBuf, name: String) {
        if self.busy.is_some() {
            return;
        }
        self.modal_error = None;
        self.modal = Some(Modal::ConfirmResetProfile { path, name });
    }

    /// Ask where to export one saved profile as JSON.
    fn request_export_profile(&mut self, path: PathBuf, name: String) {
        if self.busy.is_some() {
            return;
        }
        self.export_path_input = profile_store::default_export_path(&self.profiles_dir, &name)
            .display()
            .to_string();
        self.modal_error = None;
        self.modal = Some(Modal::ExportProfile { path, name });
    }

    /// Ask which profile file to import.
    fn request_import_profile(&mut self) {
        if self.busy.is_some() {
            return;
        }
        self.import_path_input.clear();
        self.import_name_input.clear();
        self.modal_error = None;
        self.modal = Some(Modal::ImportProfile);
    }

    /// Ask where to export one stored macro as a `.mac` file.
    fn request_export_macro(&mut self, index: usize) {
        if self.busy.is_some() || self.macros_error.is_some() {
            return;
        }
        let Some(entry) = self.macros.get(index) else {
            return;
        };
        self.export_path_input = macro_store::default_export_path(&self.macros_dir, &entry.name)
            .display()
            .to_string();
        self.modal_error = None;
        self.modal = Some(Modal::ExportMacro { index });
    }

    /// Ask which `.mac` file to import (unsaved editor edits are resolved
    /// first through the Save / Discard / Cancel prompt).
    fn request_import_macro(&mut self) {
        if self.busy.is_some() || self.macros_error.is_some() {
            return;
        }
        if self.editor_dirty() {
            self.modal_error = None;
            self.modal = Some(Modal::UnsavedMacroEditor {
                next: MacroTransition::Import,
            });
        } else {
            self.open_import_macro_modal();
        }
    }

    /// Ask before deleting one stored macro.
    fn request_delete_macro(&mut self, index: usize) {
        if self.busy.is_some() || self.macros_error.is_some() {
            return;
        }
        if self.macros.get(index).is_none() {
            return;
        }
        self.modal_error = None;
        self.modal = Some(Modal::ConfirmDeleteMacro { index });
    }

    /// Rename the profile in place. Returns true when the modal was consumed.
    fn confirm_rename_profile(&mut self, path: &Path, old_name: &str) -> bool {
        match profile_store::rename_profile(path, &self.profile_name_input) {
            Ok((_backup, new_name)) => {
                self.reload_profiles();
                if self.selected_profile.as_deref() == Some(old_name) {
                    self.selected_profile = Some(new_name.clone());
                }
                self.modal = None;
                self.modal_error = None;
                self.profile_name_input.clear();
                self.push_toast(
                    CalloutKind::Success,
                    "Profile renamed",
                    vec![format!("{old_name} → {new_name}. The mouse was not changed.")],
                );
                true
            }
            Err(e) => {
                self.modal_error = Some(e);
                false
            }
        }
    }

    /// Save the copy. Returns true when the modal was consumed.
    fn confirm_copy_profile(&mut self, path: &Path, source_name: &str) -> bool {
        match profile_store::copy_profile(
            &self.profiles_dir,
            path,
            &self.profile_name_input,
            SystemTime::now(),
        ) {
            Ok(entry) => {
                self.reload_profiles();
                self.selected_profile = Some(entry.name.clone());
                self.modal = None;
                self.modal_error = None;
                self.profile_name_input.clear();
                self.push_toast(
                    CalloutKind::Success,
                    "Profile copied",
                    vec![format!(
                        "{} - {} (copy of {source_name})",
                        entry.name, entry.summary
                    )],
                );
                true
            }
            Err(e) => {
                self.modal_error = Some(e);
                false
            }
        }
    }

    /// Replace the saved profile with factory defaults. Returns true when consumed.
    fn confirm_reset_profile(&mut self, path: &Path) -> bool {
        match profile_store::reset_profile_to_defaults(path) {
            Ok((_backup, name)) => {
                self.reload_profiles();
                self.modal = None;
                self.modal_error = None;
                self.push_toast(
                    CalloutKind::Success,
                    "Profile reset",
                    vec![format!(
                        "{name} now holds the factory-default settings and button map. The mouse was not changed."
                    )],
                );
                true
            }
            Err(e) => {
                self.modal_error = Some(e);
                false
            }
        }
    }

    /// Write the selected profile to the export path. Returns true when consumed.
    fn confirm_export_profile(&mut self, path: &Path) -> bool {
        let destination = PathBuf::from(self.export_path_input.trim());
        let result = profile_store::read_profile(path).and_then(|(backup, name)| {
            profile_store::write_export_file(&destination, &backup, &name, SystemTime::now())
                .map(|()| name)
        });
        match result {
            Ok(name) => {
                self.modal = None;
                self.modal_error = None;
                self.export_path_input.clear();
                self.push_toast(
                    CalloutKind::Success,
                    "Profile exported",
                    vec![format!("{name} → {}", destination.display())],
                );
                true
            }
            Err(e) => {
                self.modal_error = Some(e);
                false
            }
        }
    }

    /// Import the chosen file as a new local profile. Returns true when consumed.
    fn confirm_import_profile(&mut self) -> bool {
        let raw_path = self.import_path_input.trim();
        if raw_path.is_empty() {
            self.modal_error = Some("Enter the path of the profile file to import.".into());
            return false;
        }
        let source = PathBuf::from(raw_path);
        match profile_store::import_profile_file(
            &self.profiles_dir,
            &source,
            Some(self.import_name_input.as_str()),
            SystemTime::now(),
        ) {
            Ok(entry) => {
                self.reload_profiles();
                self.selected_profile = Some(entry.name.clone());
                self.modal = None;
                self.modal_error = None;
                self.import_path_input.clear();
                self.import_name_input.clear();
                self.push_toast(
                    CalloutKind::Success,
                    "Profile imported",
                    vec![format!("{} - {}", entry.name, entry.summary)],
                );
                true
            }
            Err(e) => {
                self.modal_error = Some(e);
                false
            }
        }
    }

    /// Open the Windows Mouse Properties dialog (the original app's
    /// `windowdeviceset_1` command). Only Windows settings change; the mouse
    /// is never touched.
    fn open_windows_mouse_settings(&mut self) {
        match crate::mouse_setup::open_mouse_properties() {
            Ok(()) => self.push_toast(
                CalloutKind::Success,
                "Windows mouse settings opened",
                vec![
                    "Change pointer speed, double-click speed and pointer precision in the Windows dialog. M725 Control did not change the mouse."
                        .into(),
                ],
            ),
            Err(e) => self.push_toast(
                CalloutKind::Error,
                "Could not open mouse settings",
                vec![e],
            ),
        }
    }

    fn open_save_profile(&mut self) {
        let pending = self.pending_edits();
        if !can_save_profile(self.snapshot.is_some(), self.busy.is_some(), pending) {
            return;
        }
        self.profile_name_input.clear();
        self.modal_error = None;
        self.modal = Some(Modal::SaveProfile);
    }

    /// Save the last read/applied state under the entered profile name.
    fn confirm_save_profile(&mut self) {
        if self.busy.is_some() {
            return;
        }
        let Some(snapshot) = self.snapshot.clone() else {
            self.modal_error = Some("No mouse state is loaded.".into());
            return;
        };
        let backup = Backup::from_snapshot(&snapshot);
        match profile_store::save_profile(
            &self.profiles_dir,
            &backup,
            &self.profile_name_input,
            SystemTime::now(),
        ) {
            Ok(entry) => {
                self.reload_profiles();
                self.selected_profile = Some(entry.name.clone());
                self.modal = None;
                self.modal_error = None;
                self.profile_name_input.clear();
                self.push_toast(
                    CalloutKind::Success,
                    "Profile saved",
                    vec![format!("{} - {}", entry.name, entry.summary)],
                );
            }
            Err(e) => {
                self.modal_error = Some(e);
            }
        }
    }

    /// Stage the current page's factory defaults in the draft. Nothing is
    /// written until Apply; Discard still returns to the last read state.
    /// On the Backups page this stages the whole mouse's defaults because
    /// the page has no settings of its own.
    fn restore_page_defaults(&mut self, page: Page) {
        if self.busy.is_some() {
            return;
        }
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        let result = restore_page_defaults(draft, page);
        note_result(result, &mut self.inline_error);
        if page != Page::Backups || self.inline_error.is_some() {
            return;
        }
        let pending = self
            .draft
            .as_ref()
            .map(|d| d.has_pending())
            .unwrap_or(false);
        let line = if pending {
            "Factory defaults for DPI presets, Performance, and Buttons are pending. Click Apply to write them to the mouse."
        } else {
            "The mouse settings already match the factory defaults."
        };
        self.push_toast(CalloutKind::Success, "Defaults staged", vec![line.into()]);
    }

    /// Stage every mouse default and return the theme to Dark (the app's
    /// default appearance). The theme is an app preference and changes
    /// immediately; mouse writes wait for Apply. Saved profiles and backup
    /// files are untouched.
    fn restore_app_defaults(&mut self, ctx: &Context) {
        if self.busy.is_some() {
            return;
        }
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        let result = draft.restore_all_defaults();
        note_result(result, &mut self.inline_error);
        if self.inline_error.is_some() {
            return;
        }
        self.set_theme_mode(ctx, ThemeMode::Dark);
        let pending = self.pending_edits();
        let lines = if pending {
            vec![
                "Theme returned to Dark.".into(),
                "Factory defaults for DPI presets, Performance, and Buttons are pending. Click Apply to write them to the mouse.".into(),
            ]
        } else {
            vec![
                "Theme returned to Dark.".into(),
                "The mouse settings already match the factory defaults.".into(),
            ]
        };
        self.push_toast(CalloutKind::Success, "App defaults staged", lines);
    }

    /// Send the pending draft edits straight to the mouse. No review dialog
    /// and no automatic backup: the write happens on this click.
    fn apply_pending(&mut self) {
        if self.busy.is_some() {
            return;
        }
        let Some(draft) = self.draft.as_ref() else {
            self.push_toast(
                CalloutKind::Error,
                "Could not apply changes",
                vec!["No mouse state is loaded.".into()],
            );
            return;
        };
        // Validate macro references / payload before anything is queued, so a
        // refusal sends nothing at all.
        let macro_upload = match draft.plan_macro_upload(&self.macros, &self.applied_library) {
            Ok(upload) => upload,
            Err(message) => {
                self.inline_error = Some(message.clone());
                self.push_toast(CalloutKind::Error, "Could not apply changes", vec![message]);
                return;
            }
        };
        let request = ApplyRequest {
            settings: draft.settings_target().cloned(),
            keymap: draft.keymap_target().cloned(),
            previous_keymap: draft.previous_keymap().clone(),
            macro_upload,
        };
        if request.settings.is_none() && request.keymap.is_none() && request.macro_upload.is_none() {
            return;
        }
        self.send_apply(request);
    }

    /// Queue one write on the worker. The caller guarantees the draft (if any)
    /// matches `request`.
    fn send_apply(&mut self, request: ApplyRequest) {
        if self.busy.is_some() {
            return;
        }
        self.inline_error = None;
        self.pending_request = Some(request.clone());
        self.busy = Some("Applying changes...".into());
        if self.cmd_tx.send(Command::Apply(request)).is_err() {
            self.busy = None;
            self.pending_request = None;
            self.push_toast(
                CalloutKind::Error,
                "Could not apply changes",
                vec!["The device worker stopped unexpectedly; nothing was sent.".into()],
            );
        }
    }

    // ---- worker events --------------------------------------------------

    fn handle_events(&mut self) {
        while let Ok(event) = self.evt_rx.try_recv() {
            match event {
                Event::Busy(message) => {
                    self.busy = Some(message);
                }
                Event::Link(kind) => {
                    adopt_link(&mut self.link, &mut self.battery, kind);
                    self.battery_pending = true;
                }
                Event::Battery(result) => {
                    self.battery_pending = false;
                    self.battery = Some(match result {
                        Ok(reading) => BatteryUi::Reading(reading),
                        Err(reason) => BatteryUi::Unavailable(reason),
                    });
                }
                Event::Refreshed(Ok(snapshot)) => {
                    self.busy = None;
                    self.load_error = None;
                    self.inline_error = None;
                    self.adopt_snapshot(snapshot);
                }
                Event::Refreshed(Err(message)) => {
                    self.busy = None;
                    self.link = None;
                    self.battery = None;
                    self.battery_pending = false;
                    self.load_error = Some(message);
                }
                Event::Applied(Ok(report)) => {
                    self.busy = None;
                    self.modal = None;
                    self.modal_error = None;
                    let request = self.pending_request.take();
                    if let (Some(old), Some(request)) = (self.snapshot.clone(), request.as_ref()) {
                        let next = snapshot_after_apply(&old, request, &report);
                        self.adopt_snapshot(next);
                    } else if let Some(snapshot) = report.snapshot.clone() {
                        self.adopt_snapshot(snapshot);
                    }
                    if report.macro_uploaded.is_some() {
                        // The whole current library was just echoed by the
                        // mouse; it is now the applied baseline.
                        self.applied_library = self.macros.clone();
                    }
                    self.inline_error = None;

                    let (kind, detail) = compact_apply_feedback(&report);
                    let lines = match report.macro_uploaded {
                        Some(bytes) => vec![format!("Macro list uploaded ({bytes} bytes)")],
                        None => Vec::new(),
                    };
                    self.push_toast_with_detail(kind, "Applied", lines, detail);
                }
                Event::Applied(Err(message)) => {
                    self.busy = None;
                    self.battery_pending = false;
                    self.pending_request = None;
                    self.push_toast(CalloutKind::Error, "Apply failed", vec![message]);
                }
            }
        }
    }

    // ---- developer scenarios -------------------------------------------

    fn maybe_apply_scenario(&mut self) {
        let Some(scenario) = self.scenario else {
            return;
        };
        if self.scenario_applied {
            return;
        }
        let ready = match scenario {
            Scenario::Error => self.busy.is_none() && self.snapshot.is_none(),
            Scenario::About => true,
            _ => self.draft.is_some(),
        };
        if !ready {
            return;
        }
        self.apply_scenario(scenario);
        self.scenario_applied = true;
        self.scenario_applied_at = Some(Instant::now());
    }

    fn apply_scenario(&mut self, scenario: Scenario) {
        match scenario {
            Scenario::Overview => {
                self.page = Page::Overview;
            }
            Scenario::OverviewMacro => {
                self.page = Page::Overview;
                self.seed_demo_macros();
                if let Some(draft) = self.draft.as_mut() {
                    let _ = draft.set_macro_assignment(3, 0, MacroRelease::ReleaseStop);
                    let _ = draft.set_macro_assignment(4, 1, MacroRelease::Repeat(3));
                }
            }
            Scenario::Presets => {
                self.page = Page::Presets;
            }
            Scenario::Performance => {
                self.page = Page::Performance;
            }
            Scenario::PerformanceDirty => {
                self.page = Page::Performance;
                if let Some(draft) = self.draft.as_mut() {
                    draft.set_polling(PollingRate::Hz250);
                    draft.set_debounce(Debounce::Ms12);
                    draft
                        .set_sleep_minutes(SleepField::BtLevel1, 10)
                        .expect("BtLevel1 10 min is a listed option");
                    draft
                        .set_sleep_minutes(SleepField::BtLevel2, 30)
                        .expect("BtLevel2 30 min is a listed option");
                    draft
                        .set_sleep_minutes(SleepField::G24Level1, 15)
                        .expect("G24Level1 15 min is a listed option");
                }
            }
            Scenario::Buttons => {
                self.page = Page::Buttons;
            }
            Scenario::ButtonsExtended => {
                self.page = Page::Buttons;
                if let Some(draft) = self.draft.as_mut() {
                    draft
                        .set_fire(3, 25, 4)
                        .expect("Fire 25 ms / 4 keys is a supported action");
                    let key = keyboard_key_by_name("z").expect("z is a curated keyboard key");
                    draft
                        .set_keyboard(
                            4,
                            KeyboardModifiers::CTRL.union(KeyboardModifiers::SHIFT),
                            key,
                        )
                        .expect("Ctrl + Shift + Z is a supported action");
                    draft
                        .set_action(5, KeyAction::Fixed(FixedAction::PlayPause))
                        .expect("Play/Pause is a supported fixed action");
                    draft
                        .set_action(8, KeyAction::Fixed(FixedAction::Sleep))
                        .expect("Sleep is a captured fixed action");
                    draft
                        .set_action(9, KeyAction::Fixed(FixedAction::Copy))
                        .expect("Copy is a captured fixed action");
                    draft
                        .set_action(10, KeyAction::Fixed(FixedAction::VolumePlus))
                        .expect("Volume + is a captured fixed action");
                }
            }
            Scenario::Macros => {
                self.page = Page::Macros;
                self.seed_demo_macros();
            }
            Scenario::MacrosEmpty => {
                self.page = Page::Macros;
            }
            Scenario::MacrosEditor => {
                self.page = Page::Macros;
                self.seed_demo_macros();
                if self.macros.len() > 1 {
                    self.select_macro_now(MacroSelection::Existing(1));
                }
                if self.editor_exists() {
                    // Demo an unsaved edit with a visible step selected so the
                    // selected-step editor is open in the capture. The edit
                    // changes the selected step's delay so the step count (and
                    // therefore the card height) stays at four rows.
                    if let Some(step) = self.editor_events.get_mut(1) {
                        step.delay_ms = 145;
                    }
                    self.editor_selected_row = Some(1.min(self.editor_events.len().saturating_sub(1)));
                }
            }
            Scenario::MacrosButtons => {
                self.page = Page::Buttons;
                self.seed_demo_macros();
                if let Some(draft) = self.draft.as_mut() {
                    // Assign the first rows so the inline macro timing frame
                    // (release chooser + rate) is visible without scrolling.
                    let _ = draft.set_macro_assignment(0, 0, MacroRelease::ReleaseStop);
                    let _ = draft.set_macro_assignment(1, 1, MacroRelease::Repeat(3));
                    let _ = draft.set_macro_assignment(3, 0, MacroRelease::Regular);
                }
            }
            Scenario::MacrosRecorder => {
                self.page = Page::Macros;
                self.seed_demo_macros();
                self.begin_macro_recording();
                if let Some(rec) = self.recorder.as_mut() {
                    rec.base_elapsed_ms = 2400.0;
                    rec.last_event_elapsed_ms = 1609.0;
                    rec.events = vec![
                        MacroEvent::key(453, 0x04, true),
                        MacroEvent::key(0, 0x04, false),
                        MacroEvent::key(125, 0x05, true),
                        MacroEvent::key(1031, 0x05, false),
                    ];
                }
            }
            Scenario::Backups => {
                self.page = Page::Backups;
                if let Some(entry) = self.profiles.iter().find(|p| p.readable) {
                    self.selected_profile = Some(entry.name.clone());
                }
            }
            Scenario::About => {
                self.page = Page::About;
            }
            Scenario::ProfileSave => {
                self.page = Page::Backups;
                if let Some(entry) = self.profiles.iter().find(|p| p.readable) {
                    self.selected_profile = Some(entry.name.clone());
                }
                self.profile_name_input = "Weekend".to_string();
                self.modal_error = None;
                self.modal = Some(Modal::SaveProfile);
            }
            Scenario::RenameProfile
            | Scenario::CopyProfile
            | Scenario::ConfirmResetProfile
            | Scenario::ExportProfile => {
                self.page = Page::Backups;
                let candidate = self.profiles.iter().find(|p| p.readable).cloned();
                match candidate {
                    Some(entry) => {
                        self.selected_profile = Some(entry.name.clone());
                        self.modal_error = None;
                        match scenario {
                            Scenario::RenameProfile => {
                                self.profile_name_input = entry.name.clone();
                                self.modal = Some(Modal::RenameProfile {
                                    path: entry.path,
                                    name: entry.name,
                                });
                            }
                            Scenario::CopyProfile => {
                                self.profile_name_input = copy_name_suggestion(&entry.name);
                                self.modal = Some(Modal::CopyProfile {
                                    path: entry.path,
                                    name: entry.name,
                                });
                            }
                            Scenario::ConfirmResetProfile => {
                                self.modal = Some(Modal::ConfirmResetProfile {
                                    path: entry.path,
                                    name: entry.name,
                                });
                            }
                            Scenario::ExportProfile => {
                                self.export_path_input = profile_store::default_export_path(
                                    &self.profiles_dir,
                                    &entry.name,
                                )
                                .display()
                                .to_string();
                                self.modal = Some(Modal::ExportProfile {
                                    path: entry.path,
                                    name: entry.name,
                                });
                            }
                            _ => {}
                        }
                    }
                    None => {
                        self.modal = None;
                        self.push_toast(
                            CalloutKind::Error,
                            "No seeded profile found",
                            vec!["Run with M725_GUI_SEED_DEMO_BACKUPS=1 for this scenario.".into()],
                        );
                    }
                }
            }
            Scenario::ImportProfile => {
                self.page = Page::Backups;
                self.import_path_input =
                    profile_store::default_export_path(&self.profiles_dir, "Gaming")
                        .display()
                        .to_string();
                self.import_name_input.clear();
                self.modal_error = None;
                self.modal = Some(Modal::ImportProfile);
            }
            Scenario::ConfirmDeleteProfile => {
                self.page = Page::Backups;
                let candidate = self
                    .profiles
                    .iter()
                    .find(|p| p.readable)
                    .cloned();
                match candidate {
                    Some(entry) => {
                        self.selected_profile = Some(entry.name.clone());
                        self.modal_error = None;
                        self.modal = Some(Modal::ConfirmDeleteProfile {
                            path: entry.path,
                            name: entry.name,
                        });
                    }
                    None => {
                        self.modal = None;
                        self.push_toast(
                            CalloutKind::Error,
                            "No seeded profile found",
                            vec!["Run with M725_GUI_SEED_DEMO_BACKUPS=1 for this scenario.".into()],
                        );
                    }
                }
            }
            Scenario::Error => {
                self.page = Page::Presets;
            }
            Scenario::PresetsDirty => {
                self.page = Page::Presets;
                if let Some(draft) = self.draft.as_mut() {
                    let _ = draft.set_preset_dpi(0, 450);
                    let _ = draft.set_active_preset(3);
                    let _ = draft.set_preset_enabled(3, false);
                }
            }
            Scenario::PresetsExtended => {
                self.page = Page::Presets;
                if let Some(draft) = self.draft.as_mut() {
                    // Show the top of the GUI DPI range so the 5-digit readout
                    // is exercised in the narrow stage card too.
                    let _ = draft.set_preset_dpi(0, 10000);
                    let _ = draft.set_preset_rgb(2, [255, 60, 0]);
                }
            }
            Scenario::ConfirmDeleteBackup => {
                self.page = Page::Backups;
                let candidate = self.backups.iter().find(|b| b.readable).cloned();
                match candidate {
                    Some(entry) => {
                        self.modal_error = None;
                        self.modal = Some(Modal::ConfirmDeleteBackup {
                            path: entry.path,
                            file_name: entry.file_name,
                        });
                    }
                    None => {
                        self.modal = None;
                        self.push_toast(
                            CalloutKind::Error,
                            "No seeded backup found",
                            vec!["Run with M725_GUI_SEED_DEMO_BACKUPS=1 for this scenario.".into()],
                        );
                    }
                }
            }
            Scenario::Toast => {
                self.page = Page::Presets;
                self.push_toast_with_detail(
                    CalloutKind::Warning,
                    "Applied",
                    Vec::new(),
                    vec![
                        "Settings were written and read back from the mouse.".to_string(),
                        "Button-map read-back is unreliable on this mouse: after a write the mapping takes effect and persists, but the mouse keeps returning the previous block. Read-back cannot confirm the new mapping — verify by pressing the button.".to_string(),
                    ],
                );
            }
            Scenario::ToastSuccess => {
                self.page = Page::Presets;
                self.push_toast_with_detail(
                    CalloutKind::Success,
                    "Applied",
                    Vec::new(),
                    vec!["Settings were written and read back from the mouse.".to_string()],
                );
            }
            Scenario::ConfirmRead | Scenario::ConfirmRestore => {
                self.page = Page::Presets;
                if let Some(draft) = self.draft.as_mut() {
                    let _ = draft.set_preset_dpi(0, 450);
                    let _ = draft.set_active_preset(3);
                }
                self.modal_error = None;
                if scenario == Scenario::ConfirmRead {
                    self.modal = Some(Modal::ConfirmDiscardAndRead);
                } else {
                    self.page = Page::Backups;
                    let candidate = self
                        .backups
                        .iter()
                        .find(|b| b.readable && b.file_name.starts_with("backup-"))
                        .cloned();
                    match candidate {
                        Some(entry) => {
                            self.modal = Some(Modal::ConfirmRestore {
                                path: entry.path,
                                file_name: entry.file_name,
                                profile_name: None,
                            });
                        }
                        None => {
                            self.modal = None;
                            self.push_toast(
                                CalloutKind::Error,
                                "No seeded backup found",
                                vec!["Run with M725_GUI_SEED_DEMO_BACKUPS=1 for this scenario.".into()],
                            );
                        }
                    }
                }
            }
        }
    }

    // ---- shell ----------------------------------------------------------

    fn sidebar(&mut self, ui: &mut Ui) {
        let panel_rect = ui.max_rect();
        let ctx = ui.ctx().clone();
        {
            let painter = ui.painter();
            painter.rect_filled(panel_rect, 0, SIDEBAR());
            theme::paint_grain(painter, panel_rect, &ctx);
            let border_x = panel_rect.right() - 0.5;
            painter.line_segment(
                [
                    pos2(border_x, panel_rect.top()),
                    pos2(border_x, panel_rect.bottom()),
                ],
                Stroke::new(1.0, BORDER()),
            );
        }
        Frame::new()
            .inner_margin(Margin::same(CARD_PADDING))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(ui.available_height());

                // Footer first, pinned to the bottom of the rail. The title
                // block and controls take the remaining height above it, and
                // scroll quietly if the window is shorter than the content.
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = SPACE_1;
                    // Bottom line: device status on the left, version on the right.
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_2;
                        let (dot_rect, _) = ui.allocate_exact_size(vec2(SPACE_2, 24.0), Sense::hover());
                        let (dot_color, label) = if self.busy.is_some() {
                            (TEXT_MUTED(), "Talking to the mouse…")
                        } else if self.snapshot.is_some() {
                            (SUCCESS(), self.link.map(link_label).unwrap_or("Mouse connected"))
                        } else {
                            (ERROR(), "No mouse found")
                        };
                        ui.painter().circle_filled(dot_rect.center(), 4.0, dot_color);
                        ui.label(
                            RichText::new(label)
                                .font(mono(TYPE_CAPTION))
                                .color(TEXT_SECONDARY()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(APP_VERSION)
                                    .font(mono(TYPE_CAPTION))
                                    .color(TEXT_MUTED()),
                            );
                        });
                    });
                    ui.add_space(SPACE_2);

                    // Appearance: Light / Dark / System. Applies live and is remembered.
                    if let Some(mode) = widgets::theme_switch(ui, self.theme_mode) {
                        if mode != self.theme_mode {
                            self.set_theme_mode(&ctx, mode);
                        }
                    }
                    ui.add_space(SPACE_2);

                    // Whole-app reset sits directly above the theme switch.
                    let can_reset_app = self.snapshot.is_some() && self.busy.is_none();
                    let reset_app = widgets::secondary_button(
                        ui,
                        "Restore app defaults",
                        Some(Icon::Restore),
                        can_reset_app,
                    )
                    .on_hover_text(APP_DEFAULTS_HOVER);
                    if reset_app.changed() {
                        self.restore_app_defaults(&ctx);
                    }
                    ui.add_space(SPACE_2);
                    widgets::hairline(ui);
                    ui.add_space(SPACE_3);

                    let top_height = ui.available_height();
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), top_height),
                        Layout::top_down(Align::Min),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("sidebar-top")
                                .auto_shrink([false, false])
                                .scroll_bar_visibility(
                                    egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                )
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());

                                    // Title block: satin mouse tile and wordmark.
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = SPACE_3;
                                        let (mark, _) =
                                            ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                                        icons::paint_mark(ui.painter(), mark);
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 0.0;
                                            ui.label(
                                                RichText::new("M725 Control")
                                                    .font(display(TYPE_TITLE))
                                                    .color(TEXT()),
                                            );
                                            ui.label(
                                                RichText::new("Redragon M725-LIT")
                                                    .font(body(TYPE_CAPTION))
                                                    .color(TEXT_SECONDARY()),
                                            );
                                        });
                                    });
                                    if self.demo_mode {
                                        ui.add_space(SPACE_2);
                                        let _ = widgets::stamp(
                                            ui,
                                            "DEMO · NO HARDWARE",
                                            WARNING(),
                                            mix(WARNING_SOFT(), WARNING(), 0.35),
                                            WARNING_SOFT(),
                                        )
                                        .on_hover_text(
                                            "Demo source · no hardware is touched",
                                        );
                                    }
                                    ui.add_space(SPACE_2);
                                    widgets::hairline(ui);
                                    ui.add_space(SPACE_2);

                                    // Profile selector: load a saved profile or save the current state.
                                    ui.label(
                                        RichText::new("PROFILE")
                                            .font(strong(TYPE_CAPTION))
                                            .color(TEXT_MUTED()),
                                    );
                                    ui.add_space(SPACE_2);
                                    let profiles = self.profiles.clone();
                                    let selected = self.selected_profile.clone();
                                    let has_readable = profiles.iter().any(|p| p.readable);
                                    let has_snapshot = self.snapshot.is_some();
                                    let busy = self.busy.is_some();
                                    let pending = self.pending_edits();
                                    let can_save =
                                        can_save_profile(has_snapshot, busy, pending);
                                    let can_load = has_snapshot && !busy;
                                    let mut load_choice: Option<(PathBuf, String)> = None;
                                    let mut save_clicked = false;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = SPACE_2;
                                        let combo_width = (ui.available_width()
                                            - CONTROL_HEIGHT
                                            - SPACE_2)
                                            .max(80.0);
                                        let selected_text = match (&selected, has_readable) {
                                            (Some(name), _) => name.clone(),
                                            (None, true) => "Select a profile".to_string(),
                                            (None, false) => "No profiles yet".to_string(),
                                        };
                                        ui.add_enabled_ui(can_load && has_readable, |ui| {
                                            let combo = egui::ComboBox::from_id_salt("profile-selector")
                                                .selected_text(
                                                    RichText::new(selected_text).font(body(TYPE_BODY)),
                                                )
                                                .width(combo_width)
                                                .truncate()
                                                .show_ui(ui, |ui| {
                                                    widgets::style_popup(ui);
                                                    for entry in
                                                        profiles.iter().filter(|p| p.readable)
                                                    {
                                                        let is_selected = selected.as_deref()
                                                            == Some(entry.name.as_str());
                                                        let response = ui.add(
                                                            egui::Button::selectable(
                                                                is_selected,
                                                                RichText::new(&entry.name)
                                                                    .font(body(TYPE_BODY)),
                                                            ),
                                                        );
                                                        if response.clicked() {
                                                            load_choice = Some((
                                                                entry.path.clone(),
                                                                entry.name.clone(),
                                                            ));
                                                        }
                                                    }
                                                });
                                            combo.response.accessible_name("Saved profile");
                                        });
                                        let plus = widgets::icon_button(
                                            ui,
                                            Icon::Plus,
                                            can_save,
                                            "Save current mouse state as a profile",
                                        )
                                        .on_hover_text(if pending {
                                            "Apply or discard pending changes first."
                                        } else if !has_snapshot {
                                            "No mouse state is loaded."
                                        } else {
                                            "Save current mouse state as a profile"
                                        });
                                        if plus.changed() {
                                            save_clicked = true;
                                        }
                                    });
                                    if !has_readable {
                                        ui.add_space(SPACE_2);
                                        let hint = if let Some(err) = &self.profiles_error {
                                            format!("Profiles unavailable: {err}")
                                        } else if !has_snapshot {
                                            "Connect the mouse to save a profile.".to_string()
                                        } else {
                                            "Use + to save the current mouse state.".to_string()
                                        };
                                        ui.add(
                                            Label::new(
                                                RichText::new(hint)
                                                    .font(body(TYPE_CAPTION))
                                                    .color(if self.profiles_error.is_some() {
                                                        ERROR()
                                                    } else {
                                                        TEXT_MUTED()
                                                    }),
                                            )
                                            .wrap(),
                                        );
                                    }
                                    if let Some((path, name)) = load_choice {
                                        self.request_load_profile(path, name);
                                    }
                                    if save_clicked {
                                        self.open_save_profile();
                                    }
                                    ui.add_space(SPACE_2);
                                    widgets::hairline(ui);
                                    ui.add_space(SPACE_2);

                                    let counts = self
                                        .draft
                                        .as_ref()
                                        .map(|draft| {
                                            if self.macros_error.is_some() {
                                                // Corrupt library: never claim a
                                                // macro upload is pending.
                                                pending_counts(draft)
                                            } else {
                                                pending_counts_with_library(
                                                    draft,
                                                    &self.macros,
                                                    &self.applied_library,
                                                )
                                            }
                                        })
                                        .unwrap_or([0; Page::ALL.len()]);
                                    ui.spacing_mut().item_spacing.y = SPACE_1;
                                    for (page_index, page) in
                                        Page::ALL.iter().copied().enumerate()
                                    {
                                        let pending = counts[page_index];
                                        let response = sidebar_item(
                                            ui,
                                            page,
                                            self.page == page,
                                            pending,
                                        );
                                        if response.changed() {
                                            self.page = page;
                                            self.inline_error = None;
                                        }
                                    }
                                    ui.spacing_mut().item_spacing.y = SPACE_2;
                                });
                        },
                    );
                });
            });
    }

    fn central(&mut self, ui: &mut Ui) {
        let busy = self.busy.is_some();
        let page = self.page;
        let title = page.title();
        let subtitle = page.subtitle();
        let can_restore = self.snapshot.is_some() && !busy;
        let mut refresh_clicked = false;
        let mut restore_clicked = false;
        let enter = motion::enter(
            ui.ctx(),
            Id::unique(("page-enter", page.nav_label())),
            MOTION_BASE,
        );

        with_column(ui, |ui| {
            ui.scope(|ui| {
                motion::fade(ui, enter, 0.35);
                ui.add_space(motion::settle_y(enter, 6.0));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_2;
                    ui.label(RichText::new(title).font(display(TYPE_TITLE)).color(TEXT()));
                    // The title row only carries the device read action; the
                    // per-page Restore defaults action lives in the bottom
                    // footer. About is static app info and carries no actions.
                    if !is_static_page(page) {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            refresh_clicked = widgets::secondary_button(
                                ui,
                                "Read from mouse",
                                Some(Icon::Refresh),
                                !busy,
                            )
                            .changed();
                        });
                    }
                });
                ui.add_space(SPACE_1);
                ui.add(
                    Label::new(
                        RichText::new(subtitle)
                            .font(body(TYPE_BODY))
                            .color(TEXT_SECONDARY()),
                    )
                    .wrap(),
                );
            });
        });
        if refresh_clicked {
            self.request_refresh();
        }
        ui.add_space(SPACE_6);

        if self.snapshot.is_none() && !is_static_page(page) {
            if self.busy.is_some() {
                with_column(ui, |ui| {
                    ui.add_space(SPACE_6);
                    ui.horizontal(|ui| {
                        ui.add(egui::Spinner::new().color(ACCENT()).size(16.0));
                        ui.add_space(SPACE_2);
                        ui.label(
                            RichText::new("Reading from mouse…")
                                .font(strong(TYPE_BODY))
                                .color(TEXT_SECONDARY()),
                        );
                    });
                });
            } else {
                with_column(ui, |ui| self.disconnected_state(ui));
            }
            return;
        }

        egui::ScrollArea::vertical()
            .id_salt(("page-scroll", self.page.nav_label()))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.scope(|ui| {
                    motion::fade(ui, enter, 0.35);
                    with_column(ui, |ui| {
                        self.page_body(ui);
                        if !is_static_page(page) {
                            restore_clicked = page_footer(ui, page, can_restore);
                        }
                        ui.add_space(SPACE_6);
                    });
                });
            });
        if restore_clicked {
            self.restore_page_defaults(page);
        }
    }

    fn disconnected_state(&mut self, ui: &mut Ui) {
        let message = self
            .load_error
            .clone()
            .unwrap_or_else(|| "The mouse has not been read yet.".into());
        let mut retry = false;
        let response = Frame::new()
            .fill(CARD())
            .stroke(Stroke::new(1.0, BORDER()))
            .corner_radius(CornerRadius::same(RADIUS_LG))
            .inner_margin(Margin::same(SPACE_6 as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("CONNECTION NOTE · USB OR 2.4 GHz RECEIVER")
                        .font(mono(TYPE_CAPTION))
                        .color(ACCENT()),
                );
                ui.add_space(SPACE_3);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_4;
                    let (badge, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
                    icons::paint_mark(ui.painter(), badge);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = SPACE_1;
                        ui.label(RichText::new("Mouse not connected").font(display(TYPE_TITLE)).color(TEXT()));
                        ui.add(
                            Label::new(
                                RichText::new(
                                    "M725 Control could not open the Redragon M725-LIT configuration interface.",
                                )
                                .font(body(TYPE_BODY))
                                .color(TEXT_SECONDARY()),
                            )
                            .wrap(),
                        );
                    });
                });
                ui.add_space(SPACE_4);
                Frame::new()
                    .fill(CODE_BG())
                    .stroke(Stroke::new(1.0, BORDER()))
                    .corner_radius(CornerRadius::same(RADIUS_SM))
                    .inner_margin(Margin::symmetric(SPACE_4 as i8, SPACE_3 as i8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            Label::new(RichText::new(&message).font(mono(TYPE_CAPTION)).color(ERROR()))
                                .wrap(),
                        );
                    });
                ui.add_space(SPACE_4);
                bullet_line(
                    ui,
                    "Connect the mouse with its USB cable or plug in the 2.4 GHz receiver.",
                );
                bullet_line(
                    ui,
                    "Close the original Redragon application; it holds the same configuration interface.",
                );
                bullet_line(ui, "Wake the mouse, then try reading again.");
                ui.add_space(SPACE_4);
                if widgets::primary_button(ui, "Try again", Some(Icon::Refresh), true).changed() {
                    retry = true;
                }
            });
        widgets::corner_ticks(ui.painter(), response.response.rect.shrink(5.0), BORDER_STRONG());
        if retry {
            self.start_refresh();
        }
    }

    fn page_body(&mut self, ui: &mut Ui) {
        if !is_static_page(self.page) {
            if let Some(err) = self.load_error.clone() {
                if self.snapshot.is_some() {
                    widgets::callout(
                        ui,
                        CalloutKind::Error,
                        "Could not read from the mouse",
                        &format!(
                            "{err}\nShowing the last known state. Use Read from mouse to retry."
                        ),
                    );
                    ui.add_space(SPACE_4);
                }
            }
        }
        match self.page {
            Page::Overview => self.page_overview(ui),
            Page::Presets => self.page_presets(ui),
            Page::Performance => self.page_performance(ui),
            Page::Buttons => self.page_buttons(ui),
            Page::Macros => self.page_macros(ui),
            Page::Backups => self.page_backups(ui),
            Page::About => self.page_about(ui),
        }
    }

    // ---- page: Overview ------------------------------------------------

    fn page_overview(&mut self, ui: &mut Ui) {
        let Some(draft) = self.draft.as_ref() else {
            return;
        };
        let data = overview_data(draft, &self.macros, &self.backups, &self.profiles);

        let total = ui.available_width();
        let gap = SPACE_4;
        let hero_height = 236.0;
        let right_width = 252.0;
        let hero_width = (total - gap - right_width).max(320.0);
        let stat_height = (hero_height - gap) * 0.5;
        let link_width = ((total - gap) * 0.5).floor();

        let active_value = overview_active_value(&data);
        let active_caption = overview_active_caption(&data);
        let active_dot = data.active_rgb.map(|[r, g, b]| Color32::from_rgb(r, g, b));
        let polling_value = overview_polling_value(&data);
        let polling_caption = overview_polling_caption(&data);
        let mapped_value = if data.assigned_primary >= BUTTON_RECORD_COUNT {
            "All buttons assigned".to_string()
        } else {
            format!(
                "{} of {BUTTON_RECORD_COUNT} buttons assigned",
                data.assigned_primary
            )
        };
        let saved_value = format!(
            "{} backup{} · {} profile{}",
            data.backup_count,
            if data.backup_count == 1 { "" } else { "s" },
            data.profile_count,
            if data.profile_count == 1 { "" } else { "s" },
        );

        let mut destination: Option<Page> = None;

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, 0.0);
            let _ = overview_hero_card(
                ui,
                hero_width,
                hero_height,
                &data,
                self.link,
                self.battery.as_ref(),
            );
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = gap;
                if overview_action_card(
                    ui,
                    right_width,
                    stat_height,
                    "ACTIVE STAGE",
                    &active_value,
                    &active_caption,
                    active_dot,
                    &format!("Open DPI presets. Active stage {active_value}."),
                )
                .changed()
                {
                    destination = Some(Page::Presets);
                }
                if overview_action_card(
                    ui,
                    right_width,
                    stat_height,
                    "POLLING",
                    &polling_value,
                    &polling_caption,
                    None,
                    &format!("Open Performance. Polling {polling_value}."),
                )
                .changed()
                {
                    destination = Some(Page::Performance);
                }
            });
        });

        ui.add_space(gap);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            if overview_link_card(
                ui,
                link_width,
                88.0,
                Icon::Mouse,
                "BUTTON MAP",
                &mapped_value,
                "Open button map",
                &format!("Open Buttons. {mapped_value}."),
            )
            .changed()
            {
                destination = Some(Page::Buttons);
            }
            if overview_link_card(
                ui,
                link_width,
                88.0,
                Icon::Backups,
                "SAVED STATE",
                &saved_value,
                "Open backups and profiles",
                &format!("Open Backups. {saved_value}."),
            )
            .changed()
            {
                destination = Some(Page::Backups);
            }
        });

        if let Some(page) = destination {
            self.page = page;
            self.inline_error = None;
        }
    }

    // ---- page: DPI presets ---------------------------------------------

    fn page_presets(&mut self, ui: &mut Ui) {
        let busy = self.busy.is_some();
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        let inline_error = &mut self.inline_error;

        widgets::section_header(
            ui,
            "Active stage",
            Some("The stage currently selected on the mouse"),
        );
        ui.add_space(SPACE_2);

        let mut chosen_stage: Option<usize> = None;
        ui.add_enabled_ui(!busy, |ui| {
            let gap = SPACE_3;
            let width =
                ((ui.available_width() - gap * (PRESET_COUNT as f32 - 1.0)) / PRESET_COUNT as f32)
                    .floor()
                    .max(48.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for index in 0..PRESET_COUNT {
                    let selected = draft.active_preset_index() as usize == index;
                    let preset = draft.preset(index).ok();
                    let readout = preset
                        .and_then(|preset| preset.dpi)
                        .map(model::format_thousands)
                        .unwrap_or_else(|| "—".to_string());
                    let rgb = preset.map(|p| p.rgb).unwrap_or([0x80, 0x80, 0x80]);
                    let stage_enabled = preset.map(|p| p.is_enabled()).unwrap_or(false);
                    let default_readout =
                        model::format_thousands(model::DEFAULT_PRESET_DPIS[index]);
                    if stage_station(
                        ui,
                        index,
                        selected,
                        width,
                        &readout,
                        &default_readout,
                        rgb,
                        stage_enabled,
                    )
                    .changed()
                    {
                        chosen_stage = Some(index);
                    }
                }
            });
        });
        if let Some(index) = chosen_stage {
            note_result(draft.set_active_preset(index), inline_error);
        }

        ui.add_space(SPACE_6);
        if let Some(err) = inline_error.as_deref() {
            error_line(ui, err);
            ui.add_space(SPACE_3);
        }

        widgets::section_header(ui, "Stages", Some("50 DPI steps · 50–10,000 range"));
        ui.add_space(SPACE_2);

        for index in 0..PRESET_COUNT {
            let (Ok(preset), Ok(base)) = (draft.preset(index), draft.base_preset(index)) else {
                continue;
            };
            let is_active = draft.active_preset_index() as usize == index;
            let row_dirty = preset.enabled_raw != base.enabled_raw
                || preset.dpi_encoded != base.dpi_encoded
                || preset.rgb != base.rgb;
            let title = format!("Dpi{}", index + 1);
            let dirty_t = motion::progress(
                ui.ctx(),
                Id::unique(("preset-dirty", index)),
                row_dirty,
                MOTION_BASE,
            );
            let fill = mix(CARD(), ACCENT_SOFT(), dirty_t * 0.75);
            let border = mix(BORDER(), ACCENT(), dirty_t * 0.85);

            let response = widgets::card_frame(fill, border).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_enabled_ui(!busy, |ui| {
                    ui.spacing_mut().item_spacing.y = SPACE_3;

                    // Top line: enable carriage, stage name, status chips, DPI stepper.
                    ui.horizontal(|ui| {
                        let toggle = widgets::toggle(
                            ui,
                            preset.is_enabled(),
                            true,
                            &format!("Enable {title}"),
                        );
                        if toggle.changed() {
                            note_result(
                                draft.set_preset_enabled(index, !preset.is_enabled()),
                                inline_error,
                            );
                        }
                        ui.label(RichText::new(&title).font(strong(TYPE_BODY)).color(TEXT()));
                        if is_active {
                            widgets::chip(ui, "Active", ACCENT_INK(), ACCENT_SOFT());
                        }
                        if row_dirty {
                            widgets::chip(ui, "Modified", WARNING(), WARNING_SOFT());
                        }
                        ui.add_space(SPACE_1);
                        // Under the name, show either the factory default or,
                        // once edited, the read-state value it replaces. This
                        // keeps the stepper row roomy enough at 960px wide.
                        if preset.dpi_encoded != base.dpi_encoded {
                            if let Some(base_dpi) = base.dpi {
                                let _ = widgets::strike_label(
                                    ui,
                                    &format!(
                                        "was {} DPI",
                                        model::format_thousands(base_dpi)
                                    ),
                                    TEXT_MUTED(),
                                );
                            }
                        } else {
                            ui.label(
                                RichText::new(format!(
                                    "Default {} DPI",
                                    model::format_thousands(model::DEFAULT_PRESET_DPIS[index])
                                ))
                                .font(body(TYPE_CAPTION))
                                .color(TEXT_MUTED()),
                            )
                            .on_hover_text("Factory default value for this DPI stage");
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let Some(current) = preset.dpi else {
                                ui.label(
                                    RichText::new(format!(
                                        "invalid encoding 0x{:04X}",
                                        preset.dpi_encoded
                                    ))
                                    .font(mono(TYPE_CAPTION))
                                    .color(ERROR()),
                                );
                                return;
                            };

                            let plus = widgets::icon_button(
                                ui,
                                Icon::Plus,
                                current < model::GUI_DPI_MAX,
                                &format!("Increase {title} DPI"),
                            );
                            if plus.changed() {
                                note_result(
                                    draft.set_preset_dpi(
                                        index,
                                        (current + DPI_STEP).min(model::GUI_DPI_MAX),
                                    ),
                                    inline_error,
                                );
                            }

                            let mut value = current;
                            let drag_changed = ui
                                .scope(|ui| {
                                    widgets::style_input(ui);
                                    ui.spacing_mut().interact_size =
                                        vec2(112.0, CONTROL_HEIGHT);
                                    ui.style_mut().override_font_id = Some(mono(TYPE_BODY));
                                    ui.add(
                                        egui::DragValue::new(&mut value)
                                            .range(DPI_FORMULA_MIN..=model::GUI_DPI_MAX)
                                            .speed(50.0)
                                            .update_while_editing(false)
                                            .custom_formatter(|n, _| {
                                                model::format_thousands(
                                                    n.round().max(0.0) as u32,
                                                )
                                            })
                                            .suffix(" DPI"),
                                    )
                                    .changed()
                                })
                                .inner;
                            if drag_changed {
                                note_result(draft.set_preset_dpi(index, value), inline_error);
                            }

                            let minus = widgets::icon_button(
                                ui,
                                Icon::Minus,
                                current > DPI_FORMULA_MIN,
                                &format!("Decrease {title} DPI"),
                            );
                            if minus.changed() {
                                note_result(
                                    draft.set_preset_dpi(
                                        index,
                                        current
                                            .saturating_sub(DPI_STEP)
                                            .min(model::GUI_DPI_MAX)
                                            .max(DPI_FORMULA_MIN),
                                    ),
                                    inline_error,
                                );
                            }
                        });
                    });

                    // Calibrated DPI scale across the GUI range.
                    // Invalid encodings show no slider at all.
                    if let Some(current_dpi) = preset.dpi {
                        let mut value = current_dpi;
                        let slider = widgets::step_slider(
                            ui,
                            &mut value,
                            DPI_FORMULA_MIN,
                            model::GUI_DPI_MAX,
                            DPI_STEP,
                            true,
                            &format!("{title} DPI"),
                        );
                        if slider.changed() {
                            note_result(draft.set_preset_dpi(index, value), inline_error);
                        }
                    }

                    // Colour row: LED picker, hex, was value.
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_2;
                        ui.label(RichText::new("LED").font(strong(TYPE_CAPTION)).color(TEXT_MUTED()));
                        let mut rgb = preset.rgb;
                        let picker = ui.color_edit_button_srgb(&mut rgb);
                        if picker.changed() {
                            note_result(draft.set_preset_rgb(index, rgb), inline_error);
                        }
                        ui.label(
                            RichText::new(model::rgb_hex(rgb))
                                .font(mono(TYPE_CAPTION))
                                .color(TEXT_SECONDARY()),
                        );
                        let _ = picker.on_hover_text(format!("Edit {title} LED colour"));
                        if preset.rgb != base.rgb {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let _ = widgets::strike_label(
                                    ui,
                                    &format!("was {}", model::rgb_hex(base.rgb)),
                                    TEXT_MUTED(),
                                );
                            });
                        }
                    });
                });
            });
            widgets::top_highlight(ui.painter(), response.response.rect, RADIUS_CARD);
            ui.add_space(SPACE_3);
        }

    }

    fn page_performance(&mut self, ui: &mut Ui) {
        let busy = self.busy.is_some();
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        let inline_error = &mut self.inline_error;
        let mut open_mouse_settings = false;

        // Quick mouse setup: Windows pointer/wheel settings, mirroring the
        // original app's `windowdeviceset_1` button. Sits above USB report
        // rate just like the original Other Settings page.
        widgets::section_header(
            ui,
            "QUICK MOUSE SETUP",
            Some("Windows pointer, wheel and double-click settings"),
        );
        ui.add_space(SPACE_2);
        let mouse_setup = entry_frame(CARD(), BORDER()).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = SPACE_4;
                let (icon_rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                ui.painter().rect(
                    icon_rect,
                    CornerRadius::same(RADIUS_SM),
                    CODE_BG(),
                    Stroke::new(1.0, BORDER_STRONG()),
                    StrokeKind::Inside,
                );
                icons::paint_sized(ui.painter(), Icon::Mouse, icon_rect, TEXT_MUTED());
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = SPACE_2;
                    ui.label(
                        RichText::new("Windows Mouse Properties")
                            .font(strong(TYPE_BODY))
                            .color(TEXT()),
                    );
                    ui.add(
                        Label::new(
                            RichText::new(
                                "Open the Windows mouse settings dialog to change pointer speed, double-click speed and pointer precision. This changes Windows settings on this PC, not the mouse's stored configuration.",
                            )
                            .font(body(TYPE_BODY))
                            .color(TEXT_SECONDARY()),
                        )
                        .wrap(),
                    );
                    let open = widgets::secondary_button(
                        ui,
                        "Open mouse settings",
                        Some(Icon::Mouse),
                        cfg!(target_os = "windows") && !busy,
                    )
                    .on_hover_text(crate::mouse_setup::mouse_properties_command());
                    if open.changed() {
                        open_mouse_settings = true;
                    }
                    if !cfg!(target_os = "windows") {
                        ui.label(
                            RichText::new("Quick mouse setup is only available on Windows.")
                                .font(body(TYPE_CAPTION))
                                .color(TEXT_MUTED()),
                        );
                    }
                });
            });
        });
        widgets::corner_ticks(
            ui.painter(),
            mouse_setup.response.rect.shrink(5.0),
            BORDER_STRONG(),
        );
        ui.add_space(SPACE_4);

        widgets::section_header(
            ui,
            "POLLING RATE",
            Some("How often the mouse reports to this PC"),
        );
        ui.add_space(SPACE_2);

        let current = draft.polling();
        let base = draft.base_polling();
        ui.add_enabled_ui(!busy, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let rows = [
                (
                    PollingRate::Hz125,
                    "Reports least often. Calm choice for compatibility and low USB load.",
                ),
                (
                    PollingRate::Hz250,
                    "Reports more often than 125 Hz while keeping USB load modest; broad compatibility.",
                ),
                (
                    PollingRate::Hz500,
                    "Factory default. Lowest USB load.",
                ),
                (
                    PollingRate::Hz1000,
                    "Reports twice as often; read back exactly on this mouse.",
                ),
            ];
            let last = rows.len() - 1;
            for (index, (rate, detail)) in rows.into_iter().enumerate() {
                let title = polling_title(rate);
                let selected = current == Some(rate);
                let mut subtitle = detail.to_string();
                if !selected && base == Some(rate) {
                    subtitle.push_str(" · previous setting");
                }
                let marker = if selected {
                    Some(if base == Some(rate) { "ON MOUSE" } else { "PENDING" })
                } else {
                    None
                };
                let label = format!("Polling rate {title}");
                if widgets::select_row(
                    ui,
                    selected,
                    &title,
                    &subtitle,
                    &label,
                    marker,
                    index == 0,
                    index == last,
                )
                .changed()
                {
                    draft.set_polling(rate);
                    *inline_error = None;
                }
            }
        });

        ui.add_space(SPACE_4);
        widgets::section_header(
            ui,
            "DEBOUNCE",
            Some("Click response delay in milliseconds"),
        );
        ui.add_space(SPACE_2);

        let current = draft.debounce();
        let base = draft.base_debounce();
        ui.add_enabled_ui(!busy, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let rows = [
                (
                    Debounce::Ms6,
                    "Shortest delay; clicks register as fast as the mouse allows.",
                ),
                (
                    Debounce::Ms8,
                    "Factory default. Balanced click response and contact-bounce filtering.",
                ),
                (
                    Debounce::Ms12,
                    "Longest delay; the most filtering against switch bounce.",
                ),
            ];
            let last = rows.len() - 1;
            for (index, (debounce, detail)) in rows.into_iter().enumerate() {
                let title = format!("{} ms", debounce.ms());
                let selected = current == Some(debounce);
                let mut subtitle = detail.to_string();
                if !selected && base == Some(debounce) {
                    subtitle.push_str(" · previous setting");
                }
                let marker = if selected {
                    Some(if base == Some(debounce) {
                        "ON MOUSE"
                    } else {
                        "PENDING"
                    })
                } else {
                    None
                };
                let label = format!("Debounce {title}");
                if widgets::select_row(
                    ui,
                    selected,
                    &title,
                    &subtitle,
                    &label,
                    marker,
                    index == 0,
                    index == last,
                )
                .changed()
                {
                    draft.set_debounce(debounce);
                    *inline_error = None;
                }
            }
        });

        ui.add_space(SPACE_4);
        widgets::section_header(
            ui,
            "SLEEP TIMERS",
            Some("Idle minutes before sleep; preserved if an unlisted value was read"),
        );
        ui.add_space(SPACE_2);

        for (index, field) in SleepField::ALL.into_iter().enumerate() {
            let current = draft.sleep_minutes(field);
            let base = draft.base_sleep_minutes(field);
            let dirty = current != base;
            let dirty_t = motion::progress(
                ui.ctx(),
                Id::unique(("sleep-dirty", index)),
                dirty,
                MOTION_BASE,
            );
            let fill = mix(CARD(), SURFACE_SELECTED(), dirty_t * 0.72);
            let border = mix(BORDER(), ACCENT_BORDER(), dirty_t);
            let rail = mix(BORDER_STRONG(), ACCENT(), dirty_t);
            let rule = mix(BORDER(), ACCENT_BORDER(), dirty_t * 0.7);

            let response = entry_frame(fill, border).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_enabled_ui(!busy, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        rail_index(
                            ui,
                            38.0 + SPACE_4,
                            40.0,
                            &format!("{:02}", index + 1),
                            mono(TYPE_CAPTION),
                            if dirty { ACCENT() } else { TEXT_MUTED() },
                        );
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = SPACE_2;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = SPACE_2;
                                ui.label(
                                    RichText::new(field.label()).font(strong(TYPE_BODY)).color(TEXT()),
                                );
                                if dirty {
                                    widgets::chip(ui, "Modified", WARNING(), WARNING_SOFT());
                                }

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let mut chosen: Option<u8> = None;
                                    let combo = egui::ComboBox::from_id_salt((
                                        "sleep-field",
                                        field.offset(),
                                    ))
                                    .selected_text(
                                        RichText::new(sleep_selected_text(field, current))
                                            .font(body(TYPE_BODY)),
                                    )
                                    .width(190.0)
                                    .show_ui(ui, |ui| {
                                        widgets::style_popup(ui);
                                        for &option in sleep_options(field) {
                                            let selected = option.minutes == current;
                                            let item = ui.add(egui::Button::selectable(
                                                selected,
                                                RichText::new(sleep_option_text(option))
                                                    .font(body(TYPE_BODY)),
                                            ));
                                            if item.clicked() {
                                                chosen = Some(option.minutes);
                                            }
                                        }
                                    });
                                    combo.response.accessible_name(field.label());
                                    if let Some(minutes) = chosen {
                                        note_result(
                                            draft.set_sleep_minutes(field, minutes),
                                            inline_error,
                                        );
                                    }
                                    if dirty {
                                        let _ = widgets::redline_arrow(ui);
                                        let _ = widgets::strike_label(
                                            ui,
                                            &format!("was {base} min"),
                                            TEXT_MUTED(),
                                        );
                                    }
                                });
                            });
                        });
                    });
                });
            });
            let rect = response.response.rect;
            paint_entry_rail(
                ui.painter(),
                rect,
                38.0,
                rail,
                rule,
                &format!("{:02}", index + 1),
                mono(TYPE_CAPTION),
                if dirty { ACCENT() } else { TEXT_MUTED() },
            );
            ui.add_space(SPACE_2);
        }

        if let Some(err) = inline_error.as_deref() {
            ui.add_space(SPACE_1);
            error_line(ui, err);
            ui.add_space(SPACE_2);
        }

        if open_mouse_settings {
            self.open_windows_mouse_settings();
        }
    }

    fn page_buttons(&mut self, ui: &mut Ui) {
        let busy = self.busy.is_some();
        let library = self.macros.clone();
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        let inline_error = &mut self.inline_error;

        if let Some(err) = inline_error.as_deref() {
            error_line(ui, err);
            ui.add_space(SPACE_3);
        }

        let keymap: KeyMapBlock = draft.keymap().clone();
        let previous: KeyMapBlock = draft.previous_keymap().clone();
        let records = button_records(&keymap, &previous);
        let empty_tail = !records.iter().any(|&r| r >= 8);

        widgets::section_header(
            ui,
            "ASSIGNMENTS",
            Some(if empty_tail {
                "Records 8-41 are empty on this mouse"
            } else {
                "First 6 records plus non-empty extras"
            }),
        );
        ui.add_space(SPACE_2);

        for record in records {
            let current = keymap.code(record).unwrap_or(0);
            let base = previous.code(record).unwrap_or(0);
            let dirty = current != base;
            let decoded = decode_key_action(current);
            let macro_ref = decode_macro_ref(current);
            let preserved = decoded.is_none() && macro_ref.is_none() && current != 0;
            let physical = model::record_physical_label(record);
            let dirty_t = motion::progress(
                ui.ctx(),
                Id::unique(("button-dirty", record)),
                dirty,
                MOTION_BASE,
            );
            let fill = mix(CARD(), SURFACE_SELECTED(), dirty_t * 0.72);
            let border = mix(BORDER(), ACCENT_BORDER(), dirty_t);
            let rail = mix(BORDER_STRONG(), ACCENT(), dirty_t);
            let rule = mix(BORDER(), ACCENT_BORDER(), dirty_t * 0.7);

            let response = entry_frame(fill, border).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add_enabled_ui(!busy, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        rail_index(
                            ui,
                            42.0 + SPACE_4,
                            40.0,
                            &format!("{:02}", record),
                            mono(TYPE_CAPTION),
                            if dirty { ACCENT() } else { TEXT_MUTED() },
                        );
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = SPACE_2;
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = SPACE_1;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = SPACE_2;
                                        ui.label(
                                            RichText::new(&physical).font(display(TYPE_TITLE)).color(TEXT()),
                                        );
                                        if dirty {
                                            widgets::chip(ui, "Modified", WARNING(), WARNING_SOFT());
                                        }
                                        if preserved {
                                            widgets::chip_with_icon(
                                                ui,
                                                Icon::Lock,
                                                "Preserved",
                                                TEXT_MUTED(),
                                                SURFACE_ACTIVE(),
                                            );
                                        }
                                    });
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = SPACE_2;
                                        ui.label(
                                            RichText::new(format!("0x{current:06X}"))
                                                .font(mono(TYPE_CAPTION))
                                                .color(TEXT_MUTED()),
                                        );
                                        ui.label(
                                            RichText::new("·").font(mono(TYPE_CAPTION)).color(TEXT_MUTED()),
                                        );
                                        if dirty {
                                            let _ = widgets::strike_label(
                                                ui,
                                                &format!(
                                                    "was {}",
                                                    model::key_action_change_label_with_library(
                                                        base, &library,
                                                    )
                                                ),
                                                TEXT_MUTED(),
                                            );
                                            let _ = widgets::redline_arrow(ui);
                                            ui.label(
                                                RichText::new(
                                                    model::key_action_change_label_with_library(
                                                        current, &library,
                                                    ),
                                                )
                                                .font(strong(TYPE_BODY))
                                                .color(ACCENT()),
                                            );
                                        } else {
                                            ui.label(
                                                RichText::new(code_display_with_library(
                                                    current, &library,
                                                ))
                                                .font(body(TYPE_BODY))
                                                .color(TEXT_MUTED()),
                                            );
                                        }
                                    });
                                });

                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if preserved {
                                        ui.label(
                                            RichText::new("Unknown factory code")
                                                .font(body(TYPE_BODY))
                                                .color(TEXT_MUTED()),
                                        )
                                        .on_hover_text(
                                            "This code is kept exactly as read. Only known codes can be written.",
                                        );
                                    } else {
                                        let selected_text = action_selected_label_with_library(
                                            current, &library,
                                        );
                                        let mut chosen: Option<ActionChoice> = None;
                                        let combo = egui::ComboBox::from_id_salt(("key-record", record))
                                            .selected_text(
                                                RichText::new(selected_text.clone()).font(body(TYPE_BODY)),
                                            )
                                            .width(190.0)
                                            .truncate()
                                            .show_ui(ui, |ui| {
                                                widgets::style_popup(ui);
                                                ui.set_min_width(250.0);
                                                for (index, (title, choices)) in
                                                    action_groups_with_library(&library)
                                                        .into_iter()
                                                        .enumerate()
                                                {
                                                    if index > 0 {
                                                        ui.add_space(4.0);
                                                    }
                                                    ui.label(
                                                        RichText::new(title)
                                                            .font(strong(TYPE_BODY))
                                                            .color(TEXT_MUTED()),
                                                    );
                                                    if title == "Macro" && choices.is_empty() {
                                                        ui.add(
                                                            Label::new(
                                                                RichText::new(
                                                                    "No stored macros - create one on the Macros page.",
                                                                )
                                                                .font(body(TYPE_BODY))
                                                                .color(TEXT_MUTED()),
                                                            )
                                                            .wrap(),
                                                        );
                                                    }
                                                    for choice in choices {
                                                        let selected = choice
                                                            .is_selected_for_code(current, &library);
                                                        let item = ui.add(egui::Button::selectable(
                                                            selected,
                                                            RichText::new(
                                                                choice.label_with_library(&library),
                                                            )
                                                            .font(body(TYPE_BODY)),
                                                        ));
                                                        if item.clicked() {
                                                            chosen = Some(choice);
                                                        }
                                                    }
                                                }
                                            });
                                        // The selected text truncates to the combo width so
                                        // long labels fit the row; hover shows the full label.
                                        let _ = combo.response.on_hover_text(selected_text);
                                        if let Some(choice) = chosen {
                                            match choice {
                                                ActionChoice::Macro(index) => {
                                                    let same = decode_macro_ref(current)
                                                        .map(|r| r.index as usize)
                                                        == Some(index);
                                                    if !same {
                                                        note_result(
                                                            draft.set_macro_assignment(
                                                                record,
                                                                index as u8,
                                                                MacroRelease::Regular,
                                                            ),
                                                            inline_error,
                                                        );
                                                    }
                                                }
                                                other => {
                                                    if !other.is_selected(decoded) {
                                                        note_result(
                                                            draft.set_action(
                                                                record,
                                                                other.resolve(decoded),
                                                            ),
                                                            inline_error,
                                                        );
                                                    }
                                                }
                                            }
                                        }
                                    }
                                });
                            });

                            // Inline editors for the record's current action.
                            if !busy {
                                match decoded {
                                    Some(KeyAction::Fire { interval_ms, count }) => {
                                        ui.add_space(8.0);
                                        Frame::new()
                                            .fill(CODE_BG())
                                            .stroke(Stroke::new(1.0, BORDER()))
                                            .corner_radius(CornerRadius::same(RADIUS_SM))
                                            .inner_margin(Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.spacing_mut().item_spacing.y = SPACE_2;
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.spacing_mut().item_spacing.x = SPACE_2;
                                                    ui.spacing_mut().item_spacing.y = SPACE_2;
                                                    ui.label(
                                                        RichText::new("Fire timing")
                                                            .font(strong(TYPE_BODY))
                                                            .color(ACCENT()),
                                                    );
                                                    ui.label(
                                                        RichText::new("Interval (ms)")
                                                            .font(body(TYPE_BODY))
                                                            .color(TEXT_SECONDARY()),
                                                    );
                                                    let mut interval = interval_ms;
                                                    let interval_changed = ui
                                                        .scope(|ui| {
                                                            widgets::style_input(ui);
                                                            ui.add(
                                                                egui::DragValue::new(&mut interval)
                                                                    .range(1..=255)
                                                                    .speed(1.0),
                                                            )
                                                        })
                                                        .inner
                                                        .changed();
                                                    ui.add_space(4.0);
                                                    let mut key_count = count;
                                                    ui.label(
                                                        RichText::new("Key count")
                                                            .font(body(TYPE_BODY))
                                                            .color(TEXT_SECONDARY()),
                                                    );
                                                    let count_changed = ui
                                                        .scope(|ui| {
                                                            widgets::style_input(ui);
                                                            ui.add(
                                                                egui::DragValue::new(&mut key_count)
                                                                    .range(1..=255)
                                                                    .speed(1.0),
                                                            )
                                                        })
                                                        .inner
                                                        .changed();
                                                    if interval_changed || count_changed {
                                                        note_result(
                                                            draft.set_fire(record, interval, key_count),
                                                            inline_error,
                                                        );
                                                    }
                                                });
                                            });
                                    }
                                    Some(KeyAction::Keyboard { modifiers, key }) => {
                                        ui.add_space(8.0);
                                        Frame::new()
                                            .fill(CODE_BG())
                                            .stroke(Stroke::new(1.0, BORDER()))
                                            .corner_radius(CornerRadius::same(RADIUS_SM))
                                            .inner_margin(Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.vertical(|ui| {
                                                    ui.spacing_mut().item_spacing.y = 8.0;
                                                    ui.horizontal_wrapped(|ui| {
                                                        ui.spacing_mut().item_spacing.x = SPACE_2;
                                                        ui.spacing_mut().item_spacing.y = SPACE_2;
                                                        ui.label(
                                                            RichText::new("Modifiers")
                                                                .font(strong(TYPE_BODY))
                                                                .color(ACCENT()),
                                                        );
                                                        for (flag, label) in [
                                                            (KeyboardModifiers::CTRL, "Ctrl"),
                                                            (KeyboardModifiers::SHIFT, "Shift"),
                                                            (KeyboardModifiers::ALT, "Alt"),
                                                            (KeyboardModifiers::WIN, "Win"),
                                                        ] {
                                                            let mut on = modifiers.contains(flag);
                                                            if ui.checkbox(&mut on, label).changed() {
                                                                let new_bits = if on {
                                                                    modifiers.bits() | flag.bits()
                                                                } else {
                                                                    modifiers.bits() & !flag.bits()
                                                                };
                                                                if let Some(new_modifiers) =
                                                                    KeyboardModifiers::from_bits(new_bits)
                                                                {
                                                                    note_result(
                                                                        draft.set_keyboard(
                                                                            record,
                                                                            new_modifiers,
                                                                            key,
                                                                        ),
                                                                        inline_error,
                                                                    );
                                                                }
                                                            }
                                                        }
                                                    });
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = SPACE_2;
                                                        ui.label(
                                                            RichText::new("Key")
                                                                .font(strong(TYPE_BODY))
                                                                .color(ACCENT()),
                                                        );
                                                        let mut chosen_key: Option<KeyboardKey> = None;
                                                        egui::ComboBox::from_id_salt((
                                                            "keyboard-key",
                                                            record,
                                                        ))
                                                        .selected_text(
                                                            RichText::new(key.label).font(body(TYPE_BODY)),
                                                        )
                                                        .width(150.0)
                                                        .show_ui(ui, |ui| {
                                                            widgets::style_popup(ui);
                                                            ui.set_min_width(180.0);
                                                            for (index, (title, keys)) in
                                                                keyboard_key_groups()
                                                                    .into_iter()
                                                                    .enumerate()
                                                            {
                                                                if index > 0 {
                                                                    ui.add_space(4.0);
                                                                }
                                                                ui.label(
                                                                    RichText::new(title)
                                                                        .font(strong(TYPE_BODY))
                                                                        .color(TEXT_MUTED()),
                                                                );
                                                                for option in keys {
                                                                    let selected = option.usage
                                                                        == key.usage;
                                                                    if ui
                                                                        .add(egui::Button::selectable(
                                                                            selected,
                                                                            RichText::new(option.label)
                                                                                .font(body(TYPE_BODY)),
                                                                        ))
                                                                        .clicked()
                                                                    {
                                                                        chosen_key = Some(option);
                                                                    }
                                                                }
                                                            }
                                                        });
                                                        if let Some(option) = chosen_key {
                                                            note_result(
                                                                draft.set_keyboard(
                                                                    record, modifiers, option,
                                                                ),
                                                                inline_error,
                                                            );
                                                        }
                                                    });
                                                });
                                            });
                                    }
                                    _ => {}
                                }
                                if let Some(reference) = macro_ref {
                                    ui.add_space(8.0);
                                    Frame::new()
                                        .fill(CODE_BG())
                                        .stroke(Stroke::new(1.0, BORDER()))
                                        .corner_radius(CornerRadius::same(RADIUS_SM))
                                        .inner_margin(Margin::symmetric(
                                            SPACE_3 as i8,
                                            SPACE_2 as i8,
                                        ))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing.x = SPACE_2;
                                                ui.spacing_mut().item_spacing.y = SPACE_2;
                                                ui.label(
                                                    RichText::new("Macro timing")
                                                        .font(strong(TYPE_BODY))
                                                        .color(ACCENT()),
                                                );
                                                ui.label(
                                                    RichText::new("Release")
                                                        .font(body(TYPE_BODY))
                                                        .color(TEXT_SECONDARY()),
                                                );
                                                let mut picked: Option<MacroRelease> = None;
                                                egui::ComboBox::from_id_salt((
                                                    "macro-release",
                                                    record,
                                                ))
                                                .selected_text(
                                                    RichText::new(macro_release_combo_label(
                                                        reference.release,
                                                    ))
                                                    .font(body(TYPE_BODY)),
                                                )
                                                .width(190.0)
                                                .truncate()
                                                .show_ui(ui, |ui| {
                                                    widgets::style_popup(ui);
                                                    ui.set_min_width(250.0);
                                                    for option in MacroRelease::ALL {
                                                        let selected = macro_release_same_variant(
                                                            reference.release,
                                                            option,
                                                        );
                                                        if ui
                                                            .add(egui::Button::selectable(
                                                                selected,
                                                                RichText::new(
                                                                    macro_release_combo_label(
                                                                        option,
                                                                    ),
                                                                )
                                                                .font(body(TYPE_BODY)),
                                                            ))
                                                            .clicked()
                                                        {
                                                            picked = Some(option);
                                                        }
                                                    }
                                                });
                                                if let Some(option) = picked {
                                                    let release = match option {
                                                        MacroRelease::Repeat(_) => {
                                                            match reference.release {
                                                                MacroRelease::Repeat(n) => {
                                                                    MacroRelease::Repeat(n)
                                                                }
                                                                _ => MacroRelease::Repeat(1),
                                                            }
                                                        }
                                                        other => other,
                                                    };
                                                    if release != reference.release {
                                                        note_result(
                                                            draft.set_macro_assignment(
                                                                record,
                                                                reference.index,
                                                                release,
                                                            ),
                                                            inline_error,
                                                        );
                                                    }
                                                }
                                                if let MacroRelease::Repeat(n) = reference.release
                                                {
                                                    ui.add_space(4.0);
                                                    ui.label(
                                                        RichText::new("Rate")
                                                            .font(body(TYPE_BODY))
                                                            .color(TEXT_SECONDARY()),
                                                    );
                                                    let mut rate = n;
                                                    let rate_changed = ui
                                                        .scope(|ui| {
                                                            widgets::style_input(ui);
                                                            ui.add(
                                                                egui::DragValue::new(&mut rate)
                                                                    .range(1..=255)
                                                                    .speed(1.0),
                                                            )
                                                        })
                                                        .inner
                                                        .changed();
                                                    if rate_changed && rate != n {
                                                        note_result(
                                                            draft.set_macro_assignment(
                                                                record,
                                                                reference.index,
                                                                MacroRelease::Repeat(rate),
                                                            ),
                                                            inline_error,
                                                        );
                                                    }
                                                }
                                            });
                                        });
                                }
                            }

                            if record == 0 && current != base && current != model::LEFT_CLICK_CODE {
                                ui.add_space(SPACE_2);
                                inline_note(
                                    ui,
                                    Icon::Warning,
                                    WARNING(),
                                    "Left click was moved off record 0. Give Left click to another button so you can still click after applying.",
                                );
                            }
                        });
                    });
                });
            });
            let rect = response.response.rect;
            paint_entry_rail(
                ui.painter(),
                rect,
                42.0,
                rail,
                rule,
                &format!("{:02}", record),
                mono(TYPE_CAPTION),
                if dirty { ACCENT() } else { TEXT_MUTED() },
            );
            ui.add_space(SPACE_2);
        }

        ui.add_space(SPACE_4);
        ui.add(
            Label::new(
                RichText::new(
                    "Pick controls from Mouse & DPI, Fire, Keyboard, Multimedia, System Function, Office, and Macro. Assigned Fire timings, keyboard keys, modifier combinations, and macro release modes can be edited right on the button row. Create and edit macros on the Macros page. Unknown factory codes and unsupported macro shapes stay preserved as read.",
                )
                .font(body(TYPE_BODY))
                .color(TEXT_MUTED()),
            )
            .wrap(),
        );
    }

    fn page_macros(&mut self, ui: &mut Ui) {
        let busy = self.busy.is_some();
        if let Some(err) = self.macros_error.clone() {
            widgets::section_header(ui, "MACROS", Some("Local library unavailable"));
            ui.add_space(SPACE_2);
            widgets::callout(
                ui,
                CalloutKind::Error,
                "Could not load the local macro library",
                &format!(
                    "{err}\n{}\nEditing is disabled until macros.json is fixed or removed.",
                    self.macros_dir.display()
                ),
            );
            ui.add_space(SPACE_4);
            if widgets::secondary_button(ui, "Reload library", Some(Icon::Refresh), !busy).changed()
            {
                self.reload_macros();
            }
            return;
        }
        if let Some(err) = self.inline_error.clone() {
            error_line(ui, &err);
            ui.add_space(SPACE_3);
        }

        let macros = self.macros.clone();
        let selected = self.selected_macro;
        let editor_new = self.editor_new;
        let editor_exists = self.editor_exists();
        let mut editor_name = self.editor_name.clone();
        let mut editor_events = self.editor_events.clone();
        let mut selected_row = self.editor_selected_row;
        let saved_selected = if editor_new {
            None
        } else {
            selected.filter(|&index| index < macros.len())
        };
        let usages: Vec<(usize, MacroRelease)> = saved_selected
            .and_then(|index| {
                let index = u8::try_from(index).ok()?;
                self.draft.as_ref().map(|draft| draft.macro_usage(index))
            })
            .unwrap_or_default();
        let macro_pending = self.macro_upload_pending();

        let mut select_request: Option<MacroSelection> = None;
        let mut new_clicked = false;
        let mut import_clicked = false;
        let mut export_clicked = false;
        let mut delete_clicked = false;
        let mut record_clicked = false;
        let mut save_clicked = false;
        let mut revert_clicked = false;
        let mut add_step_clicked = false;
        let mut clear_steps_clicked = false;
        let mut step_edited: Option<(usize, MacroEvent)> = None;
        let mut row_action: Option<MacroRowAction> = None;

        let renaming = if editor_new { None } else { selected };
        let name_valid = macro_store::validate_macro_name(&editor_name, &macros, renaming).is_ok();
        let unchanged = if editor_new {
            false
        } else {
            saved_selected
                .and_then(|index| macros.get(index))
                .map(|saved| saved.name == editor_name && saved.events == editor_events)
                .unwrap_or(false)
        };
        let dirty_now = !unchanged;
        let payload_error = if editor_exists && !editor_events.is_empty() {
            macro_editor_payload_error(&macros, editor_new, selected, &editor_events)
        } else {
            None
        };
        let can_save = editor_exists
            && !busy
            && dirty_now
            && name_valid
            && !editor_events.is_empty()
            && payload_error.is_none();

        let total_width = ui.available_width();
        let gap = SPACE_3;
        let left_width = (total_width * 0.32).clamp(224.0, 280.0).floor();
        let right_width = (total_width - gap - left_width).max(320.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, 0.0);

            // ---- stored macros list -------------------------------------
            ui.vertical(|ui| {
                ui.set_width(left_width);
                widgets::card_frame(CARD(), BORDER()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("Stored macros")
                            .font(display(TYPE_TITLE))
                            .color(TEXT()),
                    );
                    let count = macros.len();
                    ui.label(
                        RichText::new(format!(
                            "{count} {}",
                            if count == 1 { "macro" } else { "macros" }
                        ))
                        .font(mono(TYPE_CAPTION))
                        .color(TEXT_MUTED()),
                    );
                    ui.add_space(SPACE_3);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(SPACE_2, SPACE_2);
                        if widgets::secondary_button(ui, "New macro", Some(Icon::Plus), !busy)
                            .changed()
                        {
                            new_clicked = true;
                        }
                        if widgets::secondary_button(ui, "Import...", None, !busy).changed() {
                            import_clicked = true;
                        }
                    });
                    ui.add_space(SPACE_3);
                    widgets::hairline(ui);
                    ui.add_space(SPACE_2);
                    if macros.is_empty() {
                        ui.add(
                            Label::new(
                                RichText::new(
                                    "No macros yet. Create one, then record keys or add steps.",
                                )
                                .font(body(TYPE_BODY))
                                .color(TEXT_MUTED()),
                            )
                            .wrap(),
                        );
                    } else {
                        ui.spacing_mut().item_spacing.y = SPACE_1;
                        for (index, entry) in macros.iter().enumerate() {
                            let is_selected = saved_selected == Some(index);
                            let row = Frame::new()
                                .fill(if is_selected {
                                    SURFACE_SELECTED()
                                } else {
                                    SURFACE()
                                })
                                .stroke(Stroke::new(
                                    1.0,
                                    if is_selected { ACCENT_BORDER() } else { BORDER() },
                                ))
                                .corner_radius(CornerRadius::same(RADIUS_SM))
                                .inner_margin(Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 0.0;
                                        ui.add(
                                            Label::new(
                                                RichText::new(&entry.name)
                                                    .font(strong(TYPE_BODY))
                                                    .color(TEXT()),
                                            )
                                            .truncate(),
                                        );
                                        ui.label(
                                            RichText::new(macro_store::step_count_label(entry))
                                                .font(body(TYPE_CAPTION))
                                                .color(TEXT_MUTED()),
                                        );
                                    });
                                });
                            let response = ui
                                .interact(
                                    row.response.rect,
                                    ui.make_persistent_id(("macro-list-row", index)),
                                    Sense::click(),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if response.clicked() && !is_selected {
                                select_request = Some(MacroSelection::Existing(index));
                            }
                        }
                    }
                    ui.add_space(SPACE_3);
                    widgets::hairline(ui);
                    ui.add_space(SPACE_2);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(SPACE_2, SPACE_2);
                        let has_saved = saved_selected.is_some();
                        if widgets::secondary_button(
                            ui,
                            "Export...",
                            Some(Icon::Save),
                            !busy && has_saved,
                        )
                        .changed()
                        {
                            export_clicked = true;
                        }
                        if widgets::secondary_button(
                            ui,
                            "Delete",
                            Some(Icon::Trash),
                            !busy && has_saved,
                        )
                        .changed()
                        {
                            delete_clicked = true;
                        }
                    });
                });
            });

            // ---- macro editor -------------------------------------------
            ui.vertical(|ui| {
                ui.set_width(right_width);
                widgets::card_frame(CARD(), BORDER()).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let mut editor_actions = |ui: &mut Ui| {
                        if widgets::secondary_button(
                            ui,
                            "Revert",
                            Some(Icon::Restore),
                            !busy && dirty_now,
                        )
                        .changed()
                        {
                            revert_clicked = true;
                        }
                        ui.add_space(SPACE_2);
                        if widgets::primary_button(ui, "Save macro", Some(Icon::Save), can_save)
                            .changed()
                        {
                            save_clicked = true;
                        }
                    };
                    if editor_exists && right_width >= 480.0 {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Macro editor")
                                    .font(display(TYPE_TITLE))
                                    .color(TEXT()),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                editor_actions(ui);
                            });
                        });
                    } else {
                        ui.label(
                            RichText::new("Macro editor")
                                .font(display(TYPE_TITLE))
                                .color(TEXT()),
                        );
                        if editor_exists {
                            ui.add_space(SPACE_2);
                            // A horizontal row bounds the height of the
                            // right-aligned action strip; a bare
                            // right_to_left layout would center the buttons
                            // in the whole remaining card height.
                            ui.horizontal(|ui| {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    editor_actions(ui);
                                });
                            });
                        }
                    }
                    ui.add_space(SPACE_2);
                    if !editor_exists {
                        ui.add(
                            Label::new(
                                RichText::new(
                                    "No macro selected. Create a new macro or import a .mac file to start editing steps.",
                                )
                                .font(body(TYPE_BODY))
                                .color(TEXT_MUTED()),
                            )
                            .wrap(),
                        );
                    } else {
                        ui.label(
                            RichText::new("Name")
                                .font(strong(TYPE_BODY))
                                .color(TEXT_SECONDARY()),
                        );
                        ui.add_space(SPACE_1);
                        ui.scope(|ui| {
                            widgets::style_input(ui);
                            ui.style_mut().override_font_id = Some(body(TYPE_BODY));
                            let width = ui.available_width();
                            ui.add_sized(
                                vec2(width, CONTROL_HEIGHT),
                                egui::TextEdit::singleline(&mut editor_name)
                                    .char_limit(macro_store::MACRO_MAX_NAME_CHARS)
                                    .hint_text("Macro name")
                                    .desired_width(f32::INFINITY)
                                    .margin(Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8)),
                            );
                        });
                        let renaming = if editor_new { None } else { selected };
                        if let Err(err) =
                            macro_store::validate_macro_name(&editor_name, &macros, renaming)
                        {
                            ui.add_space(SPACE_1);
                            error_line(ui, &err);
                        }
                        ui.add_space(SPACE_1);
                        ui.label(
                            RichText::new("stored locally · not sent to the mouse")
                                .font(body(TYPE_CAPTION))
                                .color(TEXT_MUTED()),
                        );

                        ui.add_space(SPACE_3);
                        ui.scope(|ui| {
                            // Text-only row: keep it compact instead of the
                            // 40 px interactive control height.
                            ui.spacing_mut().interact_size.y = 18.0;
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("STEPS")
                                        .font(mono(TYPE_CAPTION))
                                        .color(TEXT_SECONDARY()),
                                );
                                let count = editor_events.len();
                                ui.label(
                                    RichText::new(format!(
                                        "{count} step{}",
                                        if count == 1 { "" } else { "s" }
                                    ))
                                    .font(mono(TYPE_CAPTION))
                                    .color(TEXT_MUTED()),
                                );
                            });
                        });
                        ui.add_space(SPACE_2);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(SPACE_2, SPACE_2);
                            if widgets::secondary_button(
                                ui,
                                "Add step",
                                Some(Icon::Plus),
                                !busy,
                            )
                            .changed()
                            {
                                add_step_clicked = true;
                            }
                            if widgets::secondary_button(
                                ui,
                                "Record",
                                Some(Icon::Macro),
                                !busy,
                            )
                            .changed()
                            {
                                record_clicked = true;
                            }
                            if widgets::ghost_button(
                                ui,
                                "Clear steps",
                                None,
                                !busy && !editor_events.is_empty(),
                            )
                            .changed()
                            {
                                clear_steps_clicked = true;
                            }
                        });
                        if let Some(err) = &payload_error {
                            ui.add_space(SPACE_2);
                            error_line(ui, err);
                        }

                        ui.add_space(SPACE_2);
                        let inner_width = ui.available_width();
                        let action_w = 64.0;
                        let delay_w = 84.0;
                        let key_w = (inner_width - action_w - delay_w - 44.0).max(80.0);
                        let cell = |ui: &mut Ui,
                                    width: f32,
                                    text: &str,
                                    font: FontId,
                                    color: Color32| {
                            // Allocate the full column width so the three
                            // columns line up between the header and rows;
                            // text is truncated to the cell instead of
                            // shrinking the cell.
                            let (rect, _) = ui.allocate_exact_size(vec2(width, 22.0), Sense::hover());
                            let shown = truncate_text_to_width(ui.painter(), text, &font, width);
                            ui.painter().text(
                                pos2(rect.left(), rect.center().y),
                                Align2::LEFT_CENTER,
                                shown,
                                font,
                                color,
                            );
                        };
                        ui.scope(|ui| {
                            // Text-only header: 18 px row, cells stay 22 px.
                            ui.spacing_mut().interact_size.y = 22.0;
                            ui.horizontal(|ui| {
                                ui.add_space(SPACE_2);
                                ui.spacing_mut().item_spacing.x = SPACE_2;
                                cell(
                                    ui,
                                    key_w,
                                    "Keystroke",
                                    mono(TYPE_CAPTION),
                                    TEXT_MUTED(),
                                );
                                cell(ui, action_w, "Action", mono(TYPE_CAPTION), TEXT_MUTED());
                                cell(
                                    ui,
                                    delay_w,
                                    "Delay (ms)",
                                    mono(TYPE_CAPTION),
                                    TEXT_MUTED(),
                                );
                            });
                        });
                        ui.add_space(2.0);
                        if editor_events.is_empty() {
                            Frame::new()
                                .fill(SURFACE())
                                .stroke(Stroke::new(1.0, BORDER()))
                                .corner_radius(CornerRadius::same(RADIUS_SM))
                                .inner_margin(Margin::same(SPACE_3 as i8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.add(
                                        Label::new(
                                            RichText::new(
                                                "No steps yet. Use Record or Add step.",
                                            )
                                            .font(body(TYPE_CAPTION))
                                            .color(TEXT_MUTED()),
                                        )
                                        .wrap(),
                                    );
                                });
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt("macro-step-list")
                                .max_height(190.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    // Rows are painted text cells, not
                                    // interactive controls, so they use the
                                    // compact 22 px row height.
                                    ui.spacing_mut().interact_size.y = 22.0;
                                    for (index, event) in editor_events.iter().enumerate() {
                                        let is_selected = selected_row == Some(index);
                                        let row = Frame::new()
                                            .fill(if is_selected {
                                                SURFACE_SELECTED()
                                            } else {
                                                SURFACE()
                                            })
                                            .stroke(Stroke::new(
                                                1.0,
                                                if is_selected {
                                                    ACCENT_BORDER()
                                                } else {
                                                    BORDER()
                                                },
                                            ))
                                            .corner_radius(CornerRadius::same(RADIUS_SM))
                                            .inner_margin(Margin::symmetric(
                                                SPACE_2 as i8,
                                                SPACE_1 as i8,
                                            ))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = SPACE_2;
                                                    cell(
                                                        ui,
                                                        key_w,
                                                        &macro_editor_event_label(event),
                                                        strong(TYPE_BODY),
                                                        TEXT(),
                                                    );
                                                    cell(
                                                        ui,
                                                        action_w,
                                                        if event.down { "Down" } else { "Up" },
                                                        body(TYPE_BODY),
                                                        TEXT_SECONDARY(),
                                                    );
                                                    cell(
                                                        ui,
                                                        delay_w,
                                                        &format!("{} ms", event.delay_ms),
                                                        mono(TYPE_CAPTION),
                                                        TEXT_SECONDARY(),
                                                    );
                                                });
                                            });
                                        let response = ui
                                            .interact(
                                                row.response.rect,
                                                ui.make_persistent_id(("macro-step-row", index)),
                                                Sense::click(),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                                        if response.clicked() {
                                            selected_row = Some(index);
                                        }
                                    }
                                });
                        }

                        // Selected-row editor.
                        if let Some(index) = selected_row {
                            if let Some(event) = editor_events.get(index).copied() {
                                ui.add_space(SPACE_3);
                                Frame::new()
                                    .fill(CODE_BG())
                                    .stroke(Stroke::new(1.0, BORDER()))
                                    .corner_radius(CornerRadius::same(RADIUS_SM))
                                    .inner_margin(Margin::same(SPACE_3 as i8))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            // Ghost button height gives this
                                            // row its 40 px; the STEP label is
                                            // centered against it.
                                            ui.label(
                                                RichText::new(format!("STEP {:02}", index + 1))
                                                    .font(mono(TYPE_CAPTION))
                                                    .color(ACCENT()),
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if widgets::ghost_button(
                                                        ui,
                                                        "Delete row",
                                                        Some(Icon::Trash),
                                                        !busy,
                                                    )
                                                    .changed()
                                                    {
                                                        row_action =
                                                            Some(MacroRowAction::Delete);
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(SPACE_1);
                                        let mut edited = event;
                                        let mut picked: Option<(u8, u8)> = None;
                                        let key_picker =
                                            |ui: &mut Ui, edited: &MacroEvent, picked: &mut Option<(u8, u8)>| {
                                                let current_label = macro_editor_event_label(edited);
                                                egui::ComboBox::from_id_salt("macro-step-key")
                                                    .selected_text(
                                                        RichText::new(current_label.clone())
                                                            .font(body(TYPE_BODY)),
                                                    )
                                                    .width(150.0)
                                                    .truncate()
                                                    .show_ui(ui, |ui| {
                                                        widgets::style_popup(ui);
                                                        ui.set_min_width(220.0);
                                                        for (g_index, (title, keys)) in
                                                            macro_key_choice_groups()
                                                                .into_iter()
                                                                .enumerate()
                                                        {
                                                            if g_index > 0 {
                                                                ui.add_space(4.0);
                                                            }
                                                            ui.label(
                                                                RichText::new(title)
                                                                    .font(strong(TYPE_BODY))
                                                                    .color(TEXT_MUTED()),
                                                            );
                                                            for (code, button, label) in keys {
                                                                let selected = edited.code == code
                                                                    && edited.button == button;
                                                                if ui
                                                                    .add(
                                                                        egui::Button::selectable(
                                                                            selected,
                                                                            RichText::new(label)
                                                                                .font(body(TYPE_BODY)),
                                                                        ),
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    *picked =
                                                                        Some((code, button));
                                                                }
                                                            }
                                                        }
                                                    });
                                            };
                                        let action_toggle = |ui: &mut Ui, edited: &mut MacroEvent| {
                                            if ui
                                                .add(egui::Button::selectable(
                                                    edited.down,
                                                    RichText::new("Down").font(body(TYPE_BODY)),
                                                ))
                                                .clicked()
                                            {
                                                edited.down = true;
                                            }
                                            if ui
                                                .add(egui::Button::selectable(
                                                    !edited.down,
                                                    RichText::new("Up").font(body(TYPE_BODY)),
                                                ))
                                                .clicked()
                                            {
                                                edited.down = false;
                                            }
                                        };
                                        let delay_input = |ui: &mut Ui, edited: &mut MacroEvent| {
                                            ui.label(
                                                RichText::new("Delay")
                                                    .font(body(TYPE_BODY))
                                                    .color(TEXT_SECONDARY()),
                                            );
                                            let mut delay = edited.delay_ms;
                                            ui.scope(|ui| {
                                                widgets::style_input(ui);
                                                ui.spacing_mut().interact_size.x = 76.0;
                                                if ui
                                                    .add(
                                                        egui::DragValue::new(&mut delay)
                                                            .range(0..=u16::MAX)
                                                            .speed(1.0),
                                                    )
                                                    .changed()
                                                {
                                                    edited.delay_ms = delay;
                                                }
                                            });
                                        };
                                        // One inline strip in the wide layout; the
                                        // narrow window stacks key and timing rows so
                                        // every control stays inside the card.
                                        if right_width >= 510.0 {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = SPACE_2;
                                                ui.label(
                                                    RichText::new("Key")
                                                        .font(body(TYPE_BODY))
                                                        .color(TEXT_SECONDARY()),
                                                );
                                                key_picker(ui, &edited, &mut picked);
                                                ui.add_space(SPACE_1);
                                                action_toggle(ui, &mut edited);
                                                ui.add_space(SPACE_1);
                                                delay_input(ui, &mut edited);
                                            });
                                        } else {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = SPACE_2;
                                                ui.label(
                                                    RichText::new("Key")
                                                        .font(body(TYPE_BODY))
                                                        .color(TEXT_SECONDARY()),
                                                );
                                                key_picker(ui, &edited, &mut picked);
                                            });
                                            ui.add_space(SPACE_1);
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = SPACE_2;
                                                action_toggle(ui, &mut edited);
                                                ui.add_space(SPACE_2);
                                                delay_input(ui, &mut edited);
                                            });
                                        }
                                        if let Some((code, button)) = picked {
                                            let candidate = MacroEvent {
                                                delay_ms: edited.delay_ms,
                                                code,
                                                button,
                                                down: edited.down,
                                            };
                                            if validate_macro_event(&candidate).is_ok() {
                                                edited = candidate;
                                            }
                                        }
                                        if edited != event {
                                            step_edited = Some((index, edited));
                                        }
                                        ui.add_space(SPACE_1);
                                        let count = editor_events.len();
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(SPACE_1, SPACE_1);
                                            let enabled = !busy;
                                            if widgets::ghost_button(
                                                ui,
                                                "Move to top",
                                                None,
                                                enabled && index > 0,
                                            )
                                            .changed()
                                            {
                                                row_action = Some(MacroRowAction::Top);
                                            }
                                            if widgets::ghost_button(
                                                ui,
                                                "Move up",
                                                None,
                                                enabled && index > 0,
                                            )
                                            .changed()
                                            {
                                                row_action = Some(MacroRowAction::Up);
                                            }
                                            if widgets::ghost_button(
                                                ui,
                                                "Move down",
                                                None,
                                                enabled && index + 1 < count,
                                            )
                                            .changed()
                                            {
                                                row_action = Some(MacroRowAction::Down);
                                            }
                                            if widgets::ghost_button(
                                                ui,
                                                "Move to bottom",
                                                None,
                                                enabled && index + 1 < count,
                                            )
                                            .changed()
                                            {
                                                row_action = Some(MacroRowAction::Bottom);
                                            }
                                        });
                                    });
                            }
                        }

                        // Apply structural step edits collected this frame.
                        if clear_steps_clicked {
                            editor_events.clear();
                            selected_row = None;
                        }
                        if add_step_clicked {
                            editor_events.push(MacroEvent::key(0, 0x04, true));
                            selected_row = Some(editor_events.len() - 1);
                        }
                        if let Some((row, edited)) = step_edited {
                            if let Some(slot) = editor_events.get_mut(row) {
                                *slot = edited;
                            }
                        }
                        if let (Some(action), Some(row)) = (row_action, selected_row) {
                            if row < editor_events.len() {
                                match action {
                                    MacroRowAction::Top => {
                                        let event = editor_events.remove(row);
                                        editor_events.insert(0, event);
                                        selected_row = Some(0);
                                    }
                                    MacroRowAction::Up if row > 0 => {
                                        editor_events.swap(row - 1, row);
                                        selected_row = Some(row - 1);
                                    }
                                    MacroRowAction::Down if row + 1 < editor_events.len() => {
                                        editor_events.swap(row, row + 1);
                                        selected_row = Some(row + 1);
                                    }
                                    MacroRowAction::Bottom => {
                                        let event = editor_events.remove(row);
                                        editor_events.push(event);
                                        selected_row = Some(editor_events.len() - 1);
                                    }
                                    MacroRowAction::Delete => {
                                        editor_events.remove(row);
                                        selected_row = if editor_events.is_empty() {
                                            None
                                        } else {
                                            Some(row.min(editor_events.len() - 1))
                                        };
                                    }
                                    _ => {}
                                }
                            }
                        }

                        if !usages.is_empty() {
                            ui.add_space(SPACE_4);
                            let used = usages
                                .iter()
                                .map(|(record, release)| {
                                    format!(
                                        "{} ({})",
                                        model::record_physical_label(*record),
                                        macro_release_short_label(*release)
                                    )
                                })
                                .collect::<Vec<_>>()
                                .join(", ");
                            let message = if macro_pending {
                                format!(
                                    "Used by {used}. Upload the macro list to the mouse to apply edits."
                                )
                            } else {
                                format!("Used by {used}.")
                            };
                            widgets::callout(ui, CalloutKind::Info, "Assigned buttons", &message);
                        }
                    }
                });
            });
        });

        self.editor_name = editor_name;
        self.editor_events = editor_events;
        self.editor_selected_row = selected_row;

        if let Some(selection) = select_request {
            self.request_macro_selection(selection);
        } else if new_clicked {
            self.request_macro_selection(MacroSelection::New);
        } else if import_clicked {
            self.request_import_macro();
        } else if export_clicked {
            if let Some(index) = saved_selected {
                self.request_export_macro(index);
            }
        } else if delete_clicked {
            if let Some(index) = saved_selected {
                self.request_delete_macro(index);
            }
        } else if record_clicked {
            self.begin_macro_recording();
        } else if save_clicked {
            if let Err(err) = self.save_editor_macro() {
                self.inline_error = Some(err);
            }
        } else if revert_clicked {
            self.revert_editor_macro();
        }
    }

    fn page_backups(&mut self, ui: &mut Ui) {
        let busy = self.busy.is_some();
        let has_snapshot = self.snapshot.is_some();
        let backups = self.backups.clone();
        let backups_error = self.backups_error.clone();
        let dir_display = self.backups_dir.display().to_string();
        let profiles = self.profiles.clone();
        let profiles_error = self.profiles_error.clone();
        let pending_edits = self.pending_edits();
        let profile_save_allowed = can_save_profile(has_snapshot, busy, pending_edits);
        let mut save_now = false;
        let mut restore_request: Option<(PathBuf, String)> = None;
        let mut backup_delete_request: Option<(PathBuf, String)> = None;
        let mut save_profile_clicked = false;
        let mut profile_load_request: Option<(PathBuf, String)> = None;
        let mut profile_delete_request: Option<(PathBuf, String)> = None;
        let mut profile_rename_request: Option<(PathBuf, String)> = None;
        let mut profile_copy_request: Option<(PathBuf, String)> = None;
        let mut profile_reset_request: Option<(PathBuf, String)> = None;
        let mut profile_export_request: Option<(PathBuf, String)> = None;
        let mut import_profile_clicked = false;

        // Backup folder field and the manual save action. The button shares
        // the field's 40px height and bottom edge so the row reads as one line.
        let field_width = (ui.available_width() - 192.0).max(160.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_3;
            ui.vertical(|ui| {
                ui.set_width(field_width);
                ui.spacing_mut().item_spacing.y = SPACE_1;
                ui.label(
                    RichText::new("BACKUP FOLDER")
                        .font(mono(TYPE_CAPTION))
                        .color(TEXT_MUTED()),
                );
                Frame::new()
                    .fill(CODE_BG())
                    .stroke(Stroke::new(1.0, BORDER()))
                    .corner_radius(CornerRadius::same(RADIUS_BUTTON))
                    .inner_margin(Margin::symmetric(SPACE_3 as i8, SPACE_3 as i8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            Label::new(
                                RichText::new(&dir_display)
                                    .font(mono(TYPE_CAPTION))
                                    .color(TEXT_SECONDARY()),
                            )
                            .truncate(),
                        );
                    });
            });
            ui.with_layout(Layout::right_to_left(Align::Max), |ui| {
                save_now = widgets::secondary_button(
                    ui,
                    "Save backup now",
                    Some(Icon::Save),
                    !busy && has_snapshot,
                )
                .changed();
            });
        });
        ui.add_space(SPACE_4);

        // Named local profiles, above the backups list.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_2;
            let (tick, _) = ui.allocate_exact_size(vec2(4.0, SPACE_4), Sense::hover());
            ui.painter().rect_filled(tick, CornerRadius::same(2), ACCENT());
            ui.label(
                RichText::new("PROFILES")
                    .font(mono(TYPE_CAPTION))
                    .color(TEXT_SECONDARY()),
            );
            ui.label(
                RichText::new("SAVED ON THIS PC")
                    .font(mono(TYPE_CAPTION))
                    .color(TEXT_MUTED()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let save = widgets::secondary_button(
                    ui,
                    "Save profile...",
                    Some(Icon::Plus),
                    profile_save_allowed,
                )
                .on_hover_text(if pending_edits {
                    "Apply or discard pending changes first."
                } else {
                    "Save the last state read from the mouse as a named profile"
                });
                if save.changed() {
                    save_profile_clicked = true;
                }
                ui.add_space(SPACE_2);
                let import = widgets::secondary_button(ui, "Import...", None, !busy)
                    .on_hover_text("Import a profile JSON export or a v1 backup text file");
                if import.changed() {
                    import_profile_clicked = true;
                }
            });
        });
        ui.add_space(SPACE_2);
        widgets::hairline(ui);
        ui.add_space(SPACE_2);

        if let Some(err) = &profiles_error {
            widgets::callout(ui, CalloutKind::Error, "Could not list profiles", err);
        } else if profiles.is_empty() {
            let response = Frame::new()
                .fill(SURFACE())
                .stroke(Stroke::new(1.0, BORDER()))
                .corner_radius(CornerRadius::same(RADIUS_CARD))
                .inner_margin(Margin::same(CARD_PADDING))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_4;
                        let (icon_rect, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                        ui.painter().rect(
                            icon_rect,
                            CornerRadius::same(RADIUS_SM),
                            CODE_BG(),
                            Stroke::new(1.0, BORDER_STRONG()),
                            StrokeKind::Inside,
                        );
                        icons::paint_sized(ui.painter(), Icon::Save, icon_rect, TEXT_MUTED());
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = SPACE_1;
                            ui.label(RichText::new("No profiles yet").font(display(TYPE_TITLE)).color(TEXT()));
                            ui.add(
                                Label::new(
                                    RichText::new(
                                        "Save the last state read from the mouse as a named profile. It appears in the sidebar for quick loading.",
                                    )
                                    .font(body(TYPE_BODY))
                                    .color(TEXT_SECONDARY()),
                                )
                                .wrap(),
                            );
                        });
                    });
                });
            widgets::corner_ticks(ui.painter(), response.response.rect.shrink(5.0), BORDER_STRONG());
        } else {
            for (index, entry) in profiles.iter().enumerate() {
                let mut load_clicked = false;
                let mut delete_clicked = false;
                let mut rename_clicked = false;
                let mut copy_clicked = false;
                let mut reset_clicked = false;
                let mut export_clicked = false;
                let fill = if entry.readable {
                    CARD()
                } else {
                    mix(CARD(), ERROR_SOFT(), 0.55)
                };
                let border = if entry.readable {
                    BORDER()
                } else {
                    mix(ERROR_SOFT(), ERROR(), 0.55)
                };
                let response = entry_frame(fill, border).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        rail_index(
                            ui,
                            38.0 + SPACE_4,
                            40.0,
                            &format!("{:02}", index + 1),
                            mono(TYPE_CAPTION),
                            if entry.readable { TEXT_MUTED() } else { ERROR() },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                            if widgets::secondary_button(ui, "Delete", Some(Icon::Trash), !busy)
                                .changed()
                            {
                                delete_clicked = true;
                            }
                            ui.add_space(SPACE_2);
                            if entry.readable {
                                let load = widgets::secondary_button(
                                    ui,
                                    "Load",
                                    Some(Icon::Restore),
                                    !busy && has_snapshot,
                                )
                                .on_hover_text(format!(
                                    "Write \"{}\" straight to the mouse. Pending edits are replaced.",
                                    entry.name
                                ));
                                if load.changed() {
                                    load_clicked = true;
                                }
                            } else {
                                widgets::chip_with_icon(
                                    ui,
                                    Icon::Warning,
                                    "Unreadable",
                                    ERROR(),
                                    ERROR_SOFT(),
                                );
                            }
                            ui.add_space(12.0);
                            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = SPACE_1;
                                ui.label(
                                    RichText::new(&entry.name)
                                        .font(display(TYPE_TITLE))
                                        .color(if entry.readable { TEXT() } else { ERROR() }),
                                );
                                ui.add(
                                    Label::new(
                                        RichText::new(&entry.summary)
                                            .font(body(TYPE_CAPTION))
                                            .color(if entry.readable {
                                                TEXT_SECONDARY()
                                            } else {
                                                ERROR()
                                            }),
                                    )
                                    .wrap(),
                                );
                                let time = entry
                                    .stamp_key
                                    .and_then(format_stamp_key_display)
                                    .unwrap_or_else(|| "Unknown time".to_string());
                                ui.add(
                                    Label::new(
                                        RichText::new(format!(
                                            "{time} · {}",
                                            format_size(entry.size_bytes)
                                        ))
                                        .font(mono(TYPE_CAPTION))
                                        .color(TEXT_MUTED()),
                                    )
                                    .wrap(),
                                );
                                if entry.readable {
                                    ui.add_space(SPACE_1);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing.x = SPACE_1;
                                        ui.spacing_mut().item_spacing.y = SPACE_1;
                                        let tools_enabled = !busy;
                                        if widgets::ghost_button(ui, "Rename", None, tools_enabled)
                                            .on_hover_text("Rename this saved profile")
                                            .changed()
                                        {
                                            rename_clicked = true;
                                        }
                                        if widgets::ghost_button(ui, "Copy", None, tools_enabled)
                                            .on_hover_text("Save a copy of this profile under a new name")
                                            .changed()
                                        {
                                            copy_clicked = true;
                                        }
                                        if widgets::ghost_button(ui, "Reset", None, tools_enabled)
                                            .on_hover_text("Replace this profile with the factory-default settings and button map")
                                            .changed()
                                        {
                                            reset_clicked = true;
                                        }
                                        if widgets::ghost_button(ui, "Export", None, tools_enabled)
                                            .on_hover_text("Write this profile to a JSON file")
                                            .changed()
                                        {
                                            export_clicked = true;
                                        }
                                    });
                                }
                            });
                        });
                    });
                });
                let rect = response.response.rect;
                paint_entry_rail(
                    ui.painter(),
                    rect,
                    38.0,
                    if entry.readable { ACCENT() } else { ERROR() },
                    if entry.readable {
                        BORDER()
                    } else {
                        mix(ERROR_SOFT(), ERROR(), 0.35)
                    },
                    &format!("{:02}", index + 1),
                    mono(TYPE_CAPTION),
                    if entry.readable { TEXT_MUTED() } else { ERROR() },
                );
                ui.add_space(SPACE_2);
                if load_clicked {
                    profile_load_request = Some((entry.path.clone(), entry.name.clone()));
                }
                if delete_clicked {
                    profile_delete_request = Some((entry.path.clone(), entry.name.clone()));
                }
                if rename_clicked {
                    profile_rename_request = Some((entry.path.clone(), entry.name.clone()));
                }
                if copy_clicked {
                    profile_copy_request = Some((entry.path.clone(), entry.name.clone()));
                }
                if reset_clicked {
                    profile_reset_request = Some((entry.path.clone(), entry.name.clone()));
                }
                if export_clicked {
                    profile_export_request = Some((entry.path.clone(), entry.name.clone()));
                }
            }
        }
        ui.add_space(SPACE_3);

        if let Some(err) = backups_error {
            widgets::callout(ui, CalloutKind::Error, "Could not list backups", &err);
        } else if backups.is_empty() {
            let response = Frame::new()
                .fill(SURFACE())
                .stroke(Stroke::new(1.0, BORDER()))
                .corner_radius(CornerRadius::same(RADIUS_CARD))
                .inner_margin(Margin::same(CARD_PADDING))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("BACKUPS · EMPTY")
                            .font(mono(TYPE_CAPTION))
                            .color(ACCENT()),
                    );
                    ui.add_space(SPACE_3);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_4;
                        let (icon_rect, _) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::hover());
                        ui.painter().rect(
                            icon_rect,
                            CornerRadius::same(RADIUS_SM),
                            CODE_BG(),
                            Stroke::new(1.0, BORDER_STRONG()),
                            StrokeKind::Inside,
                        );
                        icons::paint_sized(ui.painter(), Icon::Backups, icon_rect, TEXT_MUTED());
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = SPACE_1;
                            ui.label(RichText::new("No backups yet").font(display(TYPE_TITLE)).color(TEXT()));
                            ui.add(
                                Label::new(
                                    RichText::new(
                                        "Use Save backup now to keep a snapshot of the mouse's current state. Backups are created only when you ask.",
                                    )
                                    .font(body(TYPE_BODY))
                                    .color(TEXT_SECONDARY()),
                                )
                                .wrap(),
                            );
                        });
                    });
                    ui.add_space(SPACE_4);
                    if widgets::secondary_button(
                        ui,
                        "Save backup now",
                        Some(Icon::Save),
                        !busy && has_snapshot,
                    )
                    .changed()
                    {
                        save_now = true;
                    }
                });
            widgets::corner_ticks(ui.painter(), response.response.rect.shrink(5.0), BORDER_STRONG());
        } else {
            widgets::section_header(
                ui,
                "SAVED BACKUPS",
                Some(&format!(
                    "{} {} · newest first",
                    backups.len(),
                    if backups.len() == 1 { "file" } else { "files" }
                )),
            );
            ui.add_space(SPACE_2);

            for (index, entry) in backups.iter().enumerate() {
                let mut restore_clicked = false;
                let mut delete_clicked = false;
                let kind = entry_kind(&entry.file_name);
                let (stamp_text, stamp_fg, stamp_fill, stamp_border, rail_color) = match kind {
                    "Manual" => (
                        "MANUAL",
                        ACCENT_INK(),
                        ACCENT_SOFT(),
                        mix(ACCENT_SOFT(), ACCENT(), 0.55),
                        ACCENT(),
                    ),
                    _ => ("FILE", TEXT_SECONDARY(), SURFACE_ACTIVE(), BORDER_STRONG(), BORDER_STRONG()),
                };
                let readable = entry.readable;
                let fill = if readable {
                    SURFACE()
                } else {
                    mix(SURFACE(), ERROR_SOFT(), 0.55)
                };
                let border = if readable {
                    BORDER()
                } else {
                    mix(ERROR_SOFT(), ERROR(), 0.55)
                };
                let response = entry_frame(fill, border).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        rail_index(
                            ui,
                            38.0 + SPACE_4,
                            40.0,
                            &format!("{:02}", index + 1),
                            mono(TYPE_CAPTION),
                            if readable { TEXT_MUTED() } else { ERROR() },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                            if widgets::secondary_button(ui, "Delete", Some(Icon::Trash), !busy)
                                .changed()
                            {
                                delete_clicked = true;
                            }
                            ui.add_space(SPACE_2);
                            if readable {
                                let response = widgets::secondary_button(
                                    ui,
                                    "Restore",
                                    Some(Icon::Restore),
                                    !busy && has_snapshot,
                                )
                                .on_hover_text(format!(
                                    "Write {} straight to the mouse. Pending edits are replaced.",
                                    entry.file_name
                                ));
                                if response.changed() {
                                    restore_clicked = true;
                                }
                            } else {
                                widgets::chip_with_icon(
                                    ui,
                                    Icon::Warning,
                                    "Unreadable",
                                    ERROR(),
                                    ERROR_SOFT(),
                                );
                            }
                            ui.add_space(12.0);
                            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = SPACE_1;
                                let time = entry
                                    .stamp_key
                                    .and_then(format_stamp_key_display)
                                    .unwrap_or_else(|| "Unknown time".to_string());
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = SPACE_2;
                                    ui.spacing_mut().item_spacing.y = SPACE_1;
                                    let stamp = widgets::stamp(
                                        ui,
                                        stamp_text,
                                        stamp_fg,
                                        stamp_border,
                                        stamp_fill,
                                    );
                                    let _ = stamp.on_hover_text(match kind {
                                        "Manual" => "Manual backup",
                                        _ => "Backup file",
                                    });
                                    ui.label(
                                        RichText::new(&time)
                                            .font(mono(TYPE_CAPTION))
                                            .color(if readable { TEXT_SECONDARY() } else { ERROR() }),
                                    );
                                    ui.label(
                                        RichText::new("·").font(mono(TYPE_CAPTION)).color(TEXT_MUTED()),
                                    );
                                    ui.label(
                                        RichText::new(format_size(entry.size_bytes))
                                            .font(mono(TYPE_CAPTION))
                                            .color(TEXT_MUTED()),
                                    );
                                });
                                ui.add(
                                    Label::new(
                                        RichText::new(&entry.summary)
                                            .font(body(TYPE_BODY))
                                            .color(if readable { TEXT() } else { ERROR() }),
                                    )
                                    .wrap(),
                                );
                                ui.add(
                                    Label::new(
                                        RichText::new(&entry.file_name)
                                            .font(mono(TYPE_CAPTION))
                                            .color(if readable { TEXT_MUTED() } else { ERROR() }),
                                    )
                                    .wrap(),
                                );
                            });
                        });
                    });
                });
                let rect = response.response.rect;
                paint_entry_rail(
                    ui.painter(),
                    rect,
                    38.0,
                    if readable { rail_color } else { ERROR() },
                    if readable {
                        BORDER()
                    } else {
                        mix(ERROR_SOFT(), ERROR(), 0.35)
                    },
                    &format!("{:02}", index + 1),
                    mono(TYPE_CAPTION),
                    if readable { TEXT_MUTED() } else { ERROR() },
                );
                ui.add_space(SPACE_2);
                if restore_clicked {
                    restore_request = Some((entry.path.clone(), entry.file_name.clone()));
                }
                if delete_clicked {
                    backup_delete_request = Some((entry.path.clone(), entry.file_name.clone()));
                }
            }
        }

        if let Some((path, file_name)) = restore_request {
            let has_pending = self.pending_edits();
            if has_pending {
                self.modal_error = None;
                self.modal = Some(Modal::ConfirmRestore {
                    path,
                    file_name,
                    profile_name: None,
                });
            } else {
                // No dialog is open in this path, so surface a late read
                // failure as a toast instead of an unseen modal error.
                self.modal_error = None;
                self.begin_restore(path, file_name);
                if let Some(err) = self.modal_error.take() {
                    self.push_toast(CalloutKind::Error, "Could not load backup", vec![err]);
                }
            }
        }
        if let Some((path, file_name)) = backup_delete_request {
            self.request_delete_backup(path, file_name);
        }
        if let Some((path, name)) = profile_load_request {
            self.request_load_profile(path, name);
        }
        if let Some((path, name)) = profile_delete_request {
            self.request_delete_profile(path, name);
        }
        if let Some((path, name)) = profile_rename_request {
            self.request_rename_profile(path, name);
        }
        if let Some((path, name)) = profile_copy_request {
            self.request_copy_profile(path, name);
        }
        if let Some((path, name)) = profile_reset_request {
            self.request_reset_profile(path, name);
        }
        if let Some((path, name)) = profile_export_request {
            self.request_export_profile(path, name);
        }
        if import_profile_clicked {
            self.request_import_profile();
        }
        if save_profile_clicked {
            self.open_save_profile();
        }
        if save_now {
            self.save_manual_backup();
        }
    }

    // ---- page: About ---------------------------------------------------

    fn page_about(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        let (app_w, dev_w) = about_layout(width);
        let height = about_app_card_height(ui.painter(), app_w);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_4;
            about_app_card(ui, app_w, height);
            about_developer_card(ui, dev_w, height);
        });
    }

    fn action_bar(&mut self, ui: &mut Ui) {
        let busy = self.busy.is_some();
        let pending = self.pending_edits();
        let macro_pending = self.macro_upload_pending();
        let view = self.draft.as_ref().map(|draft| {
            let review = draft.review_with_library(&self.macros);
            (review.changes.len(), review.restore_from.is_some())
        });
        let total_count = view.map(|(n, _)| n).unwrap_or(0) + usize::from(macro_pending);
        let restore_from = view.map(|(_, restore)| restore).unwrap_or(false);
        let has_draft = view.is_some();
        with_column(ui, |ui| {
            let cursor = ui.cursor();
            let top = cursor.top();
            let painter = ui.painter();
            painter.line_segment(
                [pos2(cursor.left(), top + 0.5), pos2(cursor.right(), top + 0.5)],
                Stroke::new(1.0, BORDER()),
            );
            ui.add_space(SPACE_3);
            ui.horizontal(|ui| {
                if let Some(message) = self.busy.clone() {
                    ui.add(egui::Spinner::new().color(ACCENT()).size(16.0));
                    ui.add_space(SPACE_2);
                    ui.label(
                        RichText::new(message)
                            .font(strong(TYPE_BODY))
                            .color(TEXT_SECONDARY()),
                    );
                } else if has_draft {
                    if total_count == 0 {
                        let _ = icons::inline(ui, Icon::Check, TEXT_MUTED());
                        ui.label(
                            RichText::new("No pending changes")
                                .font(mono(TYPE_CAPTION))
                                .color(TEXT_MUTED()),
                        );
                    } else {
                        let (mark, _) = ui.allocate_exact_size(vec2(SPACE_2, 24.0), Sense::hover());
                        ui.painter()
                            .circle_filled(mark.center(), 4.0, ACCENT());
                        ui.label(
                            RichText::new(format!(
                                "{total_count} pending {}",
                                if total_count == 1 { "change" } else { "changes" }
                            ))
                            .font(strong(TYPE_BODY))
                            .color(TEXT()),
                        );
                        if restore_from {
                            ui.add_space(SPACE_1);
                            widgets::chip(ui, "Restore", ACCENT_INK(), ACCENT_SOFT());
                        }
                        if macro_pending {
                            ui.add_space(SPACE_1);
                            widgets::chip(ui, "Macro list upload", ACCENT_INK(), ACCENT_SOFT());
                        }
                    }
                } else {
                    ui.label(
                        RichText::new("No mouse connected")
                            .font(mono(TYPE_CAPTION))
                            .color(TEXT_MUTED()),
                    );
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let apply_clicked = widgets::primary_button(
                        ui,
                        "Apply",
                        Some(Icon::Check),
                        pending && !busy,
                    )
                    .changed();
                    ui.add_space(SPACE_2);
                    let discard_clicked = widgets::secondary_button(
                        ui,
                        "Discard",
                        Some(Icon::Restore),
                        pending && !busy,
                    )
                    .changed();
                    if apply_clicked {
                        self.apply_pending();
                    }
                    if discard_clicked {
                        self.discard_pending_changes();
                    }
                });
            });
        });
    }

    // ---- modals ---------------------------------------------------------

    fn modals(&mut self, ctx: &Context) {
        let Some(modal) = self.modal.clone() else {
            return;
        };
        let busy = self.busy.is_some();
        let key = match &modal {
            Modal::ConfirmDiscardAndRead => "confirm-read",
            Modal::ConfirmRestore {
                profile_name: Some(_),
                ..
            } => "confirm-load-profile",
            Modal::ConfirmRestore { .. } => "confirm-restore",
            Modal::SaveProfile => "save-profile",
            Modal::RenameProfile { .. } => "rename-profile",
            Modal::CopyProfile { .. } => "copy-profile",
            Modal::ConfirmResetProfile { .. } => "confirm-reset-profile",
            Modal::ExportProfile { .. } => "export-profile",
            Modal::ImportProfile => "import-profile",
            Modal::ConfirmDeleteProfile { .. } => "delete-profile",
            Modal::ConfirmDeleteBackup { .. } => "delete-backup",
            Modal::ConfirmDeleteMacro { .. } => "delete-macro",
            Modal::ExportMacro { .. } => "export-macro",
            Modal::ImportMacro => "import-macro",
            Modal::UnsavedMacroEditor { .. } => "macro-unsaved",
            Modal::Recorder => "macro-recorder",
        };
        let enter = motion::enter(ctx, Id::unique(("modal-enter", key)), MOTION_SLOW);
        let frame = Frame::new()
            .fill(CARD())
            .stroke(Stroke::new(1.0, mix(BORDER_STRONG(), ACCENT_BORDER(), 0.55)))
            .corner_radius(CornerRadius::same(RADIUS_LG))
            .inner_margin(Margin::same(SPACE_6 as i8))
            .shadow(SHADOW_MODAL());
        let response = egui::Modal::new(Id::unique("m725-modal"))
            .frame(frame)
            .backdrop_color(theme::backdrop(motion::ease_out(enter)))
            .show(ctx, |ui| {
                ui.set_width(500.0);
                ui.scope(|ui| {
                    motion::fade(ui, enter, 0.0);
                    match &modal {
                        Modal::ConfirmRestore { .. } => self.modal_confirm_restore(ui, &modal),
                        Modal::ConfirmDiscardAndRead => self.modal_confirm_read(ui),
                        Modal::SaveProfile => self.modal_save_profile(ui),
                        Modal::RenameProfile { path, name } => {
                            self.modal_profile_name(ui, path, name, false)
                        }
                        Modal::CopyProfile { path, name } => {
                            self.modal_profile_name(ui, path, name, true)
                        }
                        Modal::ConfirmResetProfile { .. } => {
                            self.modal_confirm_reset_profile(ui, &modal)
                        }
                        Modal::ExportProfile { .. } => self.modal_export_profile(ui, &modal),
                        Modal::ImportProfile => self.modal_import_profile(ui),
                        Modal::ConfirmDeleteProfile { .. } => {
                            self.modal_confirm_delete_profile(ui, &modal)
                        }
                        Modal::ConfirmDeleteBackup { .. } => {
                            self.modal_confirm_delete_backup(ui, &modal)
                        }
                        Modal::ConfirmDeleteMacro { index } => {
                            self.modal_confirm_delete_macro(ui, *index)
                        }
                        Modal::ExportMacro { index } => self.modal_export_macro(ui, *index),
                        Modal::ImportMacro => self.modal_import_macro(ui),
                        Modal::UnsavedMacroEditor { next } => {
                            self.modal_unsaved_macro_editor(ui, next)
                        }
                        Modal::Recorder => self.modal_recorder(ui),
                    }
                })
                .inner
            });
        // The action inside the modal may already have replaced or cleared it.
        if self.modal != Some(modal.clone()) {
            return;
        }
        let close_requested = response.inner;
        // Escape is a recordable key while recording; the recorder closes from
        // its Stop / Cancel buttons or a click on the backdrop.
        let recorder_escape = matches!(modal, Modal::Recorder)
            && ctx.input(|i| i.key_pressed(Key::Escape));
        let outside = if busy || recorder_escape {
            false
        } else {
            response.should_close()
        };
        // Re-read busy: an action inside the modal may have just started an
        // apply, in which case the dialog must stay open until it finishes.
        if (close_requested || outside) && self.busy.is_none() {
            if matches!(modal, Modal::Recorder) {
                self.recorder = None;
            }
            self.modal = None;
            self.modal_error = None;
        }
    }

    fn modal_confirm_read(&mut self, ui: &mut Ui) -> bool {
        let mut close = false;
        let mut confirm = false;
        let busy = self.busy.is_some();
        let modal_error = self.modal_error.clone();
        let pending = self.pending_change_count();

        ui.label(RichText::new("CONFIRM · READ").font(mono(TYPE_CAPTION)).color(ACCENT()));
        ui.add_space(SPACE_1);
        ui.label(RichText::new("Read from mouse?").font(display(TYPE_TITLE)).color(TEXT()));
        ui.add_space(SPACE_3);
        widgets::accent_rule(ui);
        ui.add_space(SPACE_3);
        let body_text = if pending > 0 {
            format!(
                "Reading reloads the device state and discards your {pending} pending {}. Nothing is written to the mouse.",
                if pending == 1 { "change" } else { "changes" }
            )
        } else {
            "Reading reloads the device state. Nothing is written to the mouse.".to_string()
        };
        ui.add(Label::new(RichText::new(body_text).font(body(TYPE_BODY)).color(TEXT_SECONDARY())).wrap());
        if let Some(err) = &modal_error {
            ui.add_space(SPACE_3);
            widgets::callout(ui, CalloutKind::Error, "Read failed", err);
        }
        ui.add_space(SPACE_6);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::primary_button(ui, "Discard & read", Some(Icon::Refresh), !busy).changed() {
                    confirm = true;
                }
                ui.add_space(SPACE_2);
                if widgets::secondary_button(ui, "Cancel", None, !busy).changed() {
                    close = true;
                }
            });
        });
        if confirm {
            self.modal = None;
            self.modal_error = None;
            self.start_refresh();
            return false;
        }
        close
    }

    fn modal_confirm_restore(&mut self, ui: &mut Ui, modal: &Modal) -> bool {
        let Modal::ConfirmRestore {
            path,
            file_name,
            profile_name,
        } = modal
        else {
            return true;
        };
        let is_profile = profile_name.is_some();
        let noun = if is_profile { "profile" } else { "backup" };
        let mut close = false;
        let mut confirm = false;
        let busy = self.busy.is_some();
        let modal_error = self.modal_error.clone();
        let pending = self.pending_change_count();

        ui.label(
            RichText::new(if is_profile {
                "CONFIRM · WRITE PROFILE"
            } else {
                "CONFIRM · WRITE BACKUP"
            })
            .font(mono(TYPE_CAPTION))
            .color(ACCENT()),
        );
        ui.add_space(SPACE_1);
        ui.label(
            RichText::new(if is_profile {
                "Write this profile to the mouse?"
            } else {
                "Write this backup to the mouse?"
            })
            .font(display(TYPE_TITLE))
            .color(TEXT()),
        );
        ui.add_space(SPACE_3);
        widgets::accent_rule(ui);
        ui.add_space(SPACE_3);
        Frame::new()
            .fill(CODE_BG())
            .stroke(Stroke::new(1.0, BORDER()))
            .corner_radius(CornerRadius::same(RADIUS_SM))
            .inner_margin(Margin::symmetric(SPACE_3 as i8, SPACE_3 as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    Label::new(RichText::new(file_name.as_str()).font(mono(TYPE_CAPTION)).color(TEXT()))
                        .wrap(),
                );
            });
        ui.add_space(SPACE_3);
        let body_text = if pending > 0 {
            format!(
                "The {noun}'s settings and button map will be written to the mouse immediately, replacing your {pending} pending {}.",
                if pending == 1 { "change" } else { "changes" }
            )
        } else {
            format!(
                "The {noun}'s settings and button map will be written to the mouse immediately."
            )
        };
        ui.add(Label::new(RichText::new(body_text).font(body(TYPE_BODY)).color(TEXT_SECONDARY())).wrap());
        if let Some(err) = &modal_error {
            ui.add_space(SPACE_3);
            widgets::callout(
                ui,
                CalloutKind::Error,
                if is_profile {
                    "Could not load profile"
                } else {
                    "Could not load backup"
                },
                err,
            );
        }
        ui.add_space(SPACE_6);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::primary_button(ui, "Write to mouse", Some(Icon::Check), !busy).changed() {
                    confirm = true;
                }
                ui.add_space(SPACE_2);
                if widgets::secondary_button(ui, "Cancel", None, !busy).changed() {
                    close = true;
                }
            });
        });
        if confirm {
            if let Some(name) = profile_name {
                self.begin_restore_profile(path.clone(), name.clone());
            } else {
                self.begin_restore(path.clone(), file_name.clone());
            }
            return false;
        }
        close
    }

    fn modal_save_profile(&mut self, ui: &mut Ui) -> bool {
        let mut close = false;
        let mut confirm = false;
        let busy = self.busy.is_some();
        let modal_error = self.modal_error.clone();
        let pending = self.pending_edits();
        let can_save = can_save_profile(self.snapshot.is_some(), busy, pending);

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = SPACE_1;
                ui.label(RichText::new("PROFILE · SAVE SHEET").font(mono(TYPE_CAPTION)).color(ACCENT()));
                ui.label(RichText::new("Save profile").font(display(TYPE_TITLE)).color(TEXT()));
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if !busy {
                    let dismiss = widgets::icon_button(ui, Icon::Close, true, "Close")
                        .on_hover_text("Close (Esc)");
                    if dismiss.changed() {
                        close = true;
                    }
                }
            });
        });
        ui.add_space(SPACE_3);
        widgets::accent_rule(ui);
        ui.add_space(SPACE_3);
        ui.add(
            Label::new(
                RichText::new(
                    "Save the last state read from the mouse as a named profile. Loading a profile writes it straight to the mouse.",
                )
                .font(body(TYPE_BODY))
                .color(TEXT_SECONDARY()),
            )
            .wrap(),
        );
        ui.add_space(12.0);
        if let Some(err) = &modal_error {
            widgets::callout(ui, CalloutKind::Error, "Could not save profile", err);
            ui.add_space(SPACE_3);
        }
        ui.label(
            RichText::new("Profile name")
                .font(strong(TYPE_BODY))
                .color(TEXT_SECONDARY()),
        );
        ui.add_space(4.0);
        let input = ui
            .scope(|ui| {
                widgets::style_input(ui);
                ui.spacing_mut().interact_size.x = ui.available_width();
                ui.style_mut().override_font_id = Some(body(TYPE_BODY));
                let width = ui.available_width();
                ui.add_sized(
                    vec2(width, CONTROL_HEIGHT),
                    egui::TextEdit::singleline(&mut self.profile_name_input)
                        .hint_text("e.g. Gaming")
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8)),
                )
            })
            .inner;
        let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if enter {
            confirm = true;
        }
        ui.add_space(SPACE_2);
        ui.add(
            Label::new(
                RichText::new(
                    "1-40 characters. Profiles are stored on this PC and stay when the app closes.",
                )
                .font(body(TYPE_BODY))
                .color(TEXT_MUTED()),
            )
            .wrap(),
        );
        ui.add_space(SPACE_6);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::primary_button(ui, "Save profile", Some(Icon::Save), can_save && !busy)
                    .changed()
                {
                    confirm = true;
                }
                ui.add_space(SPACE_2);
                if widgets::secondary_button(ui, "Cancel", None, !busy).changed() {
                    close = true;
                }
            });
        });
        if confirm && can_save && !busy {
            self.confirm_save_profile();
            return false;
        }
        close
    }

    fn modal_confirm_delete_profile(&mut self, ui: &mut Ui, modal: &Modal) -> bool {
        let Modal::ConfirmDeleteProfile { path, name } = modal else {
            return true;
        };
        let mut close = false;
        let mut confirm = false;
        let busy = self.busy.is_some();
        let modal_error = self.modal_error.clone();

        ui.label(
            RichText::new("CONFIRM · DELETE PROFILE")
                .font(mono(TYPE_CAPTION))
                .color(ACCENT()),
        );
        ui.add_space(SPACE_1);
        ui.label(RichText::new("Delete profile?").font(display(TYPE_TITLE)).color(TEXT()));
        ui.add_space(SPACE_3);
        widgets::accent_rule(ui);
        ui.add_space(SPACE_3);
        ui.add(
            Label::new(
                RichText::new(format!("Profile \"{name}\""))
                    .font(strong(TYPE_BODY))
                    .color(TEXT()),
            )
            .wrap(),
        );
        ui.add_space(4.0);
        ui.add(
            Label::new(
                RichText::new(
                    "This removes the saved profile file only. The mouse state is not changed.",
                )
                .font(body(TYPE_BODY))
                .color(TEXT_SECONDARY()),
            )
            .wrap(),
        );
        if let Some(err) = &modal_error {
            ui.add_space(SPACE_3);
            widgets::callout(ui, CalloutKind::Error, "Could not delete profile", err);
        }
        ui.add_space(SPACE_6);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::secondary_button(ui, "Delete profile", Some(Icon::Trash), !busy)
                    .changed()
                {
                    confirm = true;
                }
                ui.add_space(SPACE_2);
                if widgets::secondary_button(ui, "Cancel", None, !busy).changed() {
                    close = true;
                }
            });
        });
        if confirm {
            match profile_store::delete_profile(path) {
                Ok(()) => {
                    self.reload_profiles();
                    if self.selected_profile.as_deref() == Some(name.as_str()) {
                        self.selected_profile = None;
                    }
                    self.modal = None;
                    self.modal_error = None;
                    self.push_toast(
                        CalloutKind::Success,
                        "Profile deleted",
                        vec![format!("Removed {name}. The mouse was not changed.")],
                    );
                    return false;
                }
                Err(e) => {
                    self.modal_error = Some(e);
                }
            }
        }
        close
    }

    fn modal_confirm_delete_backup(&mut self, ui: &mut Ui, modal: &Modal) -> bool {
        let Modal::ConfirmDeleteBackup { path, file_name } = modal else {
            return true;
        };
        let mut close = false;
        let mut confirm = false;
        let busy = self.busy.is_some();
        let modal_error = self.modal_error.clone();

        ui.label(
            RichText::new("CONFIRM · DELETE BACKUP")
                .font(mono(TYPE_CAPTION))
                .color(ACCENT()),
        );
        ui.add_space(SPACE_1);
        ui.label(RichText::new("Delete backup?").font(display(TYPE_TITLE)).color(TEXT()));
        ui.add_space(SPACE_3);
        widgets::accent_rule(ui);
        ui.add_space(SPACE_3);
        Frame::new()
            .fill(CODE_BG())
            .stroke(Stroke::new(1.0, BORDER()))
            .corner_radius(CornerRadius::same(RADIUS_SM))
            .inner_margin(Margin::symmetric(SPACE_3 as i8, SPACE_3 as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    Label::new(RichText::new(file_name.as_str()).font(mono(TYPE_CAPTION)).color(TEXT()))
                        .wrap(),
                );
            });
        ui.add_space(SPACE_3);
        ui.add(
            Label::new(
                RichText::new(
                    "This removes the saved backup file only. The mouse state is not changed.",
                )
                .font(body(TYPE_BODY))
                .color(TEXT_SECONDARY()),
            )
            .wrap(),
        );
        if let Some(err) = &modal_error {
            ui.add_space(SPACE_3);
            widgets::callout(ui, CalloutKind::Error, "Could not delete backup", err);
        }
        ui.add_space(SPACE_6);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::secondary_button(ui, "Delete backup", Some(Icon::Trash), !busy)
                    .changed()
                {
                    confirm = true;
                }
                ui.add_space(SPACE_2);
                if widgets::secondary_button(ui, "Cancel", None, !busy).changed() {
                    close = true;
                }
            });
        });
        if confirm {
            match backup_store::delete_backup(path) {
                Ok(()) => {
                    self.reload_backups();
                    self.modal = None;
                    self.modal_error = None;
                    self.push_toast(
                        CalloutKind::Success,
                        "Backup deleted",
                        vec![format!("Removed {file_name}. The mouse was not changed.")],
                    );
                    return false;
                }
                Err(e) => {
                    self.modal_error = Some(e);
                }
            }
        }
        close
    }

    /// Shared modal for Rename and Copy: one profile-name text field, then
    /// `Rename` (in place) or `Save copy` (new timestamped file).
    fn modal_profile_name(
        &mut self,
        ui: &mut Ui,
        path: &Path,
        current_name: &str,
        copy_mode: bool,
    ) -> bool {
        let mut close = false;
        let mut confirm = false;
        let busy = self.busy.is_some();
        let modal_error = self.modal_error.clone();
        let (kicker, title, lede, button_label, error_title) = if copy_mode {
            (
                "PROFILE · COPY",
                "Copy profile",
                format!(
                    "Save a copy of \"{current_name}\" as a new profile. The original profile is kept, and the mouse is not changed."
                ),
                "Save copy",
                "Could not copy profile",
            )
        } else {
            (
                "PROFILE · RENAME",
                "Rename profile",
                "Change the name of this saved profile. The file, timestamp and settings stay the same, and the mouse is not changed.".to_string(),
                "Rename",
                "Could not rename profile",
            )
        };
        let hint = format!(
            "1-{} characters. Do not use these characters: {}",
            profile_store::PROFILE_MAX_NAME_CHARS,
            profile_store::PROFILE_FORBIDDEN_CHARS
        );

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = SPACE_1;
                ui.label(RichText::new(kicker).font(mono(TYPE_CAPTION)).color(ACCENT()));
                ui.label(RichText::new(title).font(display(TYPE_TITLE)).color(TEXT()));
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if !busy {
                    let dismiss = widgets::icon_button(ui, Icon::Close, true, "Close")
                        .on_hover_text("Close (Esc)");
                    if dismiss.changed() {
                        close = true;
                    }
                }
            });
        });
        ui.add_space(SPACE_3);
        widgets::accent_rule(ui);
        ui.add_space(SPACE_3);
        ui.add(
            Label::new(
                RichText::new(lede)
                    .font(body(TYPE_BODY))
                    .color(TEXT_SECONDARY()),
            )
            .wrap(),
        );
        ui.add_space(12.0);
        if let Some(err) = &modal_error {
            widgets::callout(ui, CalloutKind::Error, error_title, err);
            ui.add_space(SPACE_3);
        }
        ui.label(
            RichText::new(if copy_mode { "New profile name" } else { "Profile name" })
                .font(strong(TYPE_BODY))
                .color(TEXT_SECONDARY()),
        );
        ui.add_space(4.0);
        let input = ui
            .scope(|ui| {
                widgets::style_input(ui);
                ui.spacing_mut().interact_size.x = ui.available_width();
                ui.style_mut().override_font_id = Some(body(TYPE_BODY));
                let width = ui.available_width();
                ui.add_sized(
                    vec2(width, CONTROL_HEIGHT),
                    egui::TextEdit::singleline(&mut self.profile_name_input)
                        .hint_text("e.g. Gaming")
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8)),
                )
            })
            .inner;
        let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if enter {
            confirm = true;
        }
        ui.add_space(SPACE_2);
        ui.add(
            Label::new(
                RichText::new(hint)
                    .font(body(TYPE_BODY))
                    .color(TEXT_MUTED()),
            )
            .wrap(),
        );
        ui.add_space(SPACE_6);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::primary_button(ui, button_label, Some(Icon::Save), !busy).changed() {
                    confirm = true;
                }
                ui.add_space(SPACE_2);
                if widgets::secondary_button(ui, "Cancel", None, !busy).changed() {
                    close = true;
                }
            });
        });
        if confirm && !busy {
            if copy_mode {
                self.confirm_copy_profile(path, current_name);
            } else {
                self.confirm_rename_profile(path, current_name);
            }
            return false;
        }
        close
    }

    fn modal_confirm_reset_profile(&mut self, ui: &mut Ui, modal: &Modal) -> bool {
        let Modal::ConfirmResetProfile { path, name } = modal else {
            return true;
        };
        let mut close = false;
        let mut confirm = false;
        let busy = self.busy.is_some();
        let modal_error = self.modal_error.clone();

        ui.label(
            RichText::new("CONFIRM · RESET PROFILE")
                .font(mono(TYPE_CAPTION))
                .color(ACCENT()),
        );
        ui.add_space(SPACE_1);
        ui.label(RichText::new("Reset to default settings?").font(display(TYPE_TITLE)).color(TEXT()));
        ui.add_space(SPACE_3);
        widgets::accent_rule(ui);
        ui.add_space(SPACE_3);
        ui.add(
            Label::new(
                RichText::new(format!("Profile \"{name}\""))
                    .font(strong(TYPE_BODY))
                    .color(TEXT()),
            )
            .wrap(),
        );
        ui.add_space(4.0);
        ui.add(
            Label::new(
                RichText::new(
                    "This replaces the saved profile's DPI presets, Performance settings and button map with the factory defaults. The profile name stays the same, and the mouse state is not changed.",
                )
                .font(body(TYPE_BODY))
                .color(TEXT_SECONDARY()),
            )
            .wrap(),
        );
        if let Some(err) = &modal_error {
            ui.add_space(SPACE_3);
            widgets::callout(ui, CalloutKind::Error, "Could not reset profile", err);
        }
        ui.add_space(SPACE_6);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::secondary_button(ui, "Reset to defaults", Some(Icon::Refresh), !busy)
                    .changed()
                {
                    confirm = true;
                }
                ui.add_space(SPACE_2);
                if widgets::secondary_button(ui, "Cancel", None, !busy).changed() {
                    close = true;
                }
            });
        });
        if confirm && !busy {
            self.confirm_reset_profile(path);
            return false;
        }
        close
    }

    fn modal_export_profile(&mut self, ui: &mut Ui, modal: &Modal) -> bool {
        let Modal::ExportProfile { path, name } = modal else {
            return true;
        };
        let mut close = false;
        let mut confirm = false;
        let busy = self.busy.is_some();
        let modal_error = self.modal_error.clone();

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = SPACE_1;
                ui.label(RichText::new("PROFILE · EXPORT").font(mono(TYPE_CAPTION)).color(ACCENT()));
                ui.label(RichText::new("Export profile").font(display(TYPE_TITLE)).color(TEXT()));
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if !busy {
                    let dismiss = widgets::icon_button(ui, Icon::Close, true, "Close")
                        .on_hover_text("Close (Esc)");
                    if dismiss.changed() {
                        close = true;
                    }
                }
            });
        });
        ui.add_space(SPACE_3);
        widgets::accent_rule(ui);
        ui.add_space(SPACE_3);
        ui.add(
            Label::new(
                RichText::new(format!(
                    "Write \"{name}\" to a JSON file that can be imported on this PC or another one. Nothing is written to the mouse."
                ))
                .font(body(TYPE_BODY))
                .color(TEXT_SECONDARY()),
            )
            .wrap(),
        );
        ui.add_space(12.0);
        if let Some(err) = &modal_error {
            widgets::callout(ui, CalloutKind::Error, "Could not export profile", err);
            ui.add_space(SPACE_3);
        }
        ui.label(
            RichText::new("Export file")
                .font(strong(TYPE_BODY))
                .color(TEXT_SECONDARY()),
        );
        ui.add_space(4.0);
        let input = ui
            .scope(|ui| {
                widgets::style_input(ui);
                ui.spacing_mut().interact_size.x = ui.available_width();
                ui.style_mut().override_font_id = Some(body(TYPE_BODY));
                let width = ui.available_width();
                ui.add_sized(
                    vec2(width, CONTROL_HEIGHT),
                    egui::TextEdit::singleline(&mut self.export_path_input)
                        .hint_text("e.g. exports\\Gaming.json")
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8)),
                )
            })
            .inner;
        let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if enter {
            confirm = true;
        }
        ui.add_space(SPACE_2);
        ui.add(
            Label::new(
                RichText::new(
                    "Existing files are never overwritten. Missing folders are created automatically.",
                )
                .font(body(TYPE_BODY))
                .color(TEXT_MUTED()),
            )
            .wrap(),
        );
        ui.add_space(SPACE_6);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::primary_button(ui, "Export", Some(Icon::Save), !busy).changed() {
                    confirm = true;
                }
                ui.add_space(SPACE_2);
                if widgets::secondary_button(ui, "Cancel", None, !busy).changed() {
                    close = true;
                }
            });
        });
        if confirm && !busy {
            self.confirm_export_profile(path);
            return false;
        }
        close
    }

    fn modal_import_profile(&mut self, ui: &mut Ui) -> bool {
        let mut close = false;
        let mut confirm = false;
        let busy = self.busy.is_some();
        let modal_error = self.modal_error.clone();

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = SPACE_1;
                ui.label(RichText::new("PROFILE · IMPORT").font(mono(TYPE_CAPTION)).color(ACCENT()));
                ui.label(RichText::new("Import profile").font(display(TYPE_TITLE)).color(TEXT()));
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if !busy {
                    let dismiss = widgets::icon_button(ui, Icon::Close, true, "Close")
                        .on_hover_text("Close (Esc)");
                    if dismiss.changed() {
                        close = true;
                    }
                }
            });
        });
        ui.add_space(SPACE_3);
        widgets::accent_rule(ui);
        ui.add_space(SPACE_3);
        ui.add(
            Label::new(
                RichText::new(
                    "Import a profile JSON export or a plain v1 backup/profile text file as a new saved profile. Nothing is written to the mouse.",
                )
                .font(body(TYPE_BODY))
                .color(TEXT_SECONDARY()),
            )
            .wrap(),
        );
        ui.add_space(12.0);
        if let Some(err) = &modal_error {
            widgets::callout(ui, CalloutKind::Error, "Could not import profile", err);
            ui.add_space(SPACE_3);
        }
        ui.label(
            RichText::new("Profile file")
                .font(strong(TYPE_BODY))
                .color(TEXT_SECONDARY()),
        );
        ui.add_space(4.0);
        let file_input = ui
            .scope(|ui| {
                widgets::style_input(ui);
                ui.spacing_mut().interact_size.x = ui.available_width();
                ui.style_mut().override_font_id = Some(body(TYPE_BODY));
                let width = ui.available_width();
                ui.add_sized(
                    vec2(width, CONTROL_HEIGHT),
                    egui::TextEdit::singleline(&mut self.import_path_input)
                        .hint_text("Path to a .json export or .txt backup")
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8)),
                )
            })
            .inner;
        ui.add_space(SPACE_3);
        ui.label(
            RichText::new("Save as (optional)")
                .font(strong(TYPE_BODY))
                .color(TEXT_SECONDARY()),
        );
        ui.add_space(4.0);
        let name_input = ui
            .scope(|ui| {
                widgets::style_input(ui);
                ui.spacing_mut().interact_size.x = ui.available_width();
                ui.style_mut().override_font_id = Some(body(TYPE_BODY));
                let width = ui.available_width();
                ui.add_sized(
                    vec2(width, CONTROL_HEIGHT),
                    egui::TextEdit::singleline(&mut self.import_name_input)
                        .hint_text("Leave empty to use the name in the file")
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8)),
                )
            })
            .inner;
        let enter = (file_input.lost_focus() || name_input.lost_focus())
            && ui.input(|i| i.key_pressed(Key::Enter));
        if enter {
            confirm = true;
        }
        ui.add_space(SPACE_2);
        ui.add(
            Label::new(
                RichText::new(
                    "Profiles with the same name (ignoring case) are refused. Imported profiles get a fresh timestamp.",
                )
                .font(body(TYPE_BODY))
                .color(TEXT_MUTED()),
            )
            .wrap(),
        );
        ui.add_space(SPACE_6);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::primary_button(ui, "Import", Some(Icon::Save), !busy).changed() {
                    confirm = true;
                }
                ui.add_space(SPACE_2);
                if widgets::secondary_button(ui, "Cancel", None, !busy).changed() {
                    close = true;
                }
            });
        });
        if confirm && !busy {
            self.confirm_import_profile();
            return false;
        }
        close
    }

    fn modal_confirm_delete_macro(&mut self, ui: &mut Ui, index: usize) -> bool {
        let mut close = false;
        let mut confirm = false;
        let busy = self.busy.is_some();
        let modal_error = self.modal_error.clone();
        let Some(entry) = self.macros.get(index).cloned() else {
            return true;
        };
        let usage_count = self
            .draft
            .as_ref()
            .map(|draft| {
                let idx = u8::try_from(index).unwrap_or(u8::MAX);
                draft.macro_usage(idx).len()
            })
            .unwrap_or(0);

        ui.label(
            RichText::new("CONFIRM · DELETE MACRO")
                .font(mono(TYPE_CAPTION))
                .color(ACCENT()),
        );
        ui.add_space(SPACE_1);
        ui.label(RichText::new("Delete macro?").font(display(TYPE_TITLE)).color(TEXT()));
        ui.add_space(SPACE_3);
        widgets::accent_rule(ui);
        ui.add_space(SPACE_3);
        Frame::new()
            .fill(CODE_BG())
            .stroke(Stroke::new(1.0, BORDER()))
            .corner_radius(CornerRadius::same(RADIUS_SM))
            .inner_margin(Margin::symmetric(SPACE_3 as i8, SPACE_3 as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    Label::new(
                        RichText::new(format!(
                            "{} — {}",
                            entry.name,
                            macro_store::step_count_label(&entry)
                        ))
                        .font(mono(TYPE_CAPTION))
                        .color(TEXT()),
                    )
                    .wrap(),
                );
            });
        ui.add_space(SPACE_3);
        let message = if usage_count > 0 {
            format!(
                "Macro \"{}\" is assigned to {} {}. They will be reset to their default actions when you click Apply.",
                entry.name,
                usage_count,
                if usage_count == 1 { "button" } else { "buttons" }
            )
        } else {
            format!(
                "Delete \"{}\" from the local macro library. No button in the current button map uses it; the mouse is not changed until Apply.",
                entry.name
            )
        };
        ui.add(
            Label::new(RichText::new(message).font(body(TYPE_BODY)).color(TEXT_SECONDARY())).wrap(),
        );
        if let Some(err) = &modal_error {
            ui.add_space(SPACE_3);
            widgets::callout(ui, CalloutKind::Error, "Could not delete macro", err);
        }
        ui.add_space(SPACE_6);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::secondary_button(ui, "Delete macro", Some(Icon::Trash), !busy).changed()
                {
                    confirm = true;
                }
                ui.add_space(SPACE_2);
                if widgets::secondary_button(ui, "Cancel", None, !busy).changed() {
                    close = true;
                }
            });
        });
        if confirm && !busy {
            match self.delete_macro_at(index) {
                Ok(_) => {
                    self.modal = None;
                    self.modal_error = None;
                    return false;
                }
                Err(e) => {
                    self.modal_error = Some(e);
                }
            }
        }
        close
    }

    fn modal_export_macro(&mut self, ui: &mut Ui, index: usize) -> bool {
        let mut close = false;
        let mut confirm = false;
        let busy = self.busy.is_some();
        let modal_error = self.modal_error.clone();
        let Some(name) = self.macros.get(index).map(|m| m.name.clone()) else {
            return true;
        };

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = SPACE_1;
                ui.label(RichText::new("MACRO · EXPORT").font(mono(TYPE_CAPTION)).color(ACCENT()));
                ui.label(RichText::new("Export macro").font(display(TYPE_TITLE)).color(TEXT()));
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if !busy {
                    let dismiss = widgets::icon_button(ui, Icon::Close, true, "Close")
                        .on_hover_text("Close (Esc)");
                    if dismiss.changed() {
                        close = true;
                    }
                }
            });
        });
        ui.add_space(SPACE_3);
        widgets::accent_rule(ui);
        ui.add_space(SPACE_3);
        ui.add(
            Label::new(
                RichText::new(format!(
                    "Write \"{name}\" to a .mac file that can be imported on this PC or another one. Nothing is written to the mouse."
                ))
                .font(body(TYPE_BODY))
                .color(TEXT_SECONDARY()),
            )
            .wrap(),
        );
        ui.add_space(12.0);
        if let Some(err) = &modal_error {
            widgets::callout(ui, CalloutKind::Error, "Could not export macro", err);
            ui.add_space(SPACE_3);
        }
        ui.label(
            RichText::new("Export file")
                .font(strong(TYPE_BODY))
                .color(TEXT_SECONDARY()),
        );
        ui.add_space(4.0);
        let input = ui
            .scope(|ui| {
                widgets::style_input(ui);
                ui.spacing_mut().interact_size.x = ui.available_width();
                ui.style_mut().override_font_id = Some(body(TYPE_BODY));
                let width = ui.available_width();
                ui.add_sized(
                    vec2(width, CONTROL_HEIGHT),
                    egui::TextEdit::singleline(&mut self.export_path_input)
                        .hint_text("e.g. exports\\macros\\macro_1.mac")
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8)),
                )
            })
            .inner;
        let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if enter {
            confirm = true;
        }
        ui.add_space(SPACE_2);
        ui.add(
            Label::new(
                RichText::new(
                    "Existing files are never overwritten. Missing folders are created automatically.",
                )
                .font(body(TYPE_BODY))
                .color(TEXT_MUTED()),
            )
            .wrap(),
        );
        ui.add_space(SPACE_6);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::primary_button(ui, "Export", Some(Icon::Save), !busy).changed() {
                    confirm = true;
                }
                ui.add_space(SPACE_2);
                if widgets::secondary_button(ui, "Cancel", None, !busy).changed() {
                    close = true;
                }
            });
        });
        if confirm && !busy {
            if self.confirm_export_macro(index) {
                return false;
            }
        }
        close
    }

    fn modal_import_macro(&mut self, ui: &mut Ui) -> bool {
        let mut close = false;
        let mut confirm = false;
        let busy = self.busy.is_some();
        let modal_error = self.modal_error.clone();

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = SPACE_1;
                ui.label(RichText::new("MACRO · IMPORT").font(mono(TYPE_CAPTION)).color(ACCENT()));
                ui.label(RichText::new("Import macro").font(display(TYPE_TITLE)).color(TEXT()));
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if !busy {
                    let dismiss = widgets::icon_button(ui, Icon::Close, true, "Close")
                        .on_hover_text("Close (Esc)");
                    if dismiss.changed() {
                        close = true;
                    }
                }
            });
        });
        ui.add_space(SPACE_3);
        widgets::accent_rule(ui);
        ui.add_space(SPACE_3);
        ui.add(
            Label::new(
                RichText::new(
                    "Import a .mac file as a new macro in the local library. It is stored locally and is not sent to the mouse.",
                )
                .font(body(TYPE_BODY))
                .color(TEXT_SECONDARY()),
            )
            .wrap(),
        );
        ui.add_space(12.0);
        if let Some(err) = &modal_error {
            widgets::callout(ui, CalloutKind::Error, "Could not import macro", err);
            ui.add_space(SPACE_3);
        }
        ui.label(
            RichText::new("Macro file")
                .font(strong(TYPE_BODY))
                .color(TEXT_SECONDARY()),
        );
        ui.add_space(4.0);
        let input = ui
            .scope(|ui| {
                widgets::style_input(ui);
                ui.spacing_mut().interact_size.x = ui.available_width();
                ui.style_mut().override_font_id = Some(body(TYPE_BODY));
                let width = ui.available_width();
                ui.add_sized(
                    vec2(width, CONTROL_HEIGHT),
                    egui::TextEdit::singleline(&mut self.import_path_input)
                        .hint_text("Path to a .mac file")
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8)),
                )
            })
            .inner;
        let enter = input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if enter {
            confirm = true;
        }
        ui.add_space(SPACE_2);
        ui.add(
            Label::new(
                RichText::new(
                    "The macro gets a unique local name. Imported macros can be assigned on the Buttons page.",
                )
                .font(body(TYPE_BODY))
                .color(TEXT_MUTED()),
            )
            .wrap(),
        );
        ui.add_space(SPACE_6);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::primary_button(ui, "Import", Some(Icon::Save), !busy).changed() {
                    confirm = true;
                }
                ui.add_space(SPACE_2);
                if widgets::secondary_button(ui, "Cancel", None, !busy).changed() {
                    close = true;
                }
            });
        });
        if confirm && !busy {
            if self.confirm_import_macro() {
                return false;
            }
        }
        close
    }

    fn modal_unsaved_macro_editor(&mut self, ui: &mut Ui, next: &MacroTransition) -> bool {
        let mut close = false;
        let mut save = false;
        let mut discard = false;
        let busy = self.busy.is_some();
        let modal_error = self.modal_error.clone();
        let editor_new = self.editor_new;
        let trimmed = self.editor_name.trim().to_string();
        let name_check = self.editor_name_validation();
        let no_steps = self.editor_events.is_empty();
        let payload_error = if no_steps {
            None
        } else {
            macro_editor_payload_error(
                &self.macros,
                editor_new,
                self.selected_macro,
                &self.editor_events,
            )
        };
        let can_save = name_check.is_ok() && !no_steps && payload_error.is_none() && !busy;
        let subject = if trimmed.is_empty() {
            "This macro".to_string()
        } else {
            format!("\"{trimmed}\"")
        };

        ui.label(
            RichText::new("MACRO · UNSAVED EDITS")
                .font(mono(TYPE_CAPTION))
                .color(ACCENT()),
        );
        ui.add_space(SPACE_1);
        ui.label(
            RichText::new("Save changes to this macro?")
                .font(display(TYPE_TITLE))
                .color(TEXT()),
        );
        ui.add_space(SPACE_3);
        widgets::accent_rule(ui);
        ui.add_space(SPACE_3);
        ui.add(
            Label::new(
                RichText::new(format!(
                    "{subject} has unsaved edits in the macro editor. Save them to the local library before continuing, discard the edits, or stay here."
                ))
                .font(body(TYPE_BODY))
                .color(TEXT_SECONDARY()),
            )
            .wrap(),
        );
        if let Err(err) = &name_check {
            ui.add_space(SPACE_2);
            error_line(ui, err);
        }
        if no_steps {
            ui.add_space(SPACE_2);
            ui.add(
                Label::new(
                    RichText::new("Add at least one step before saving the macro.")
                        .font(body(TYPE_BODY))
                        .color(TEXT_SECONDARY()),
                )
                .wrap(),
            );
        }
        if let Some(err) = &payload_error {
            ui.add_space(SPACE_2);
            error_line(ui, err);
        }
        if let Some(err) = &modal_error {
            ui.add_space(SPACE_3);
            widgets::callout(ui, CalloutKind::Error, "Could not save macro", err);
        }
        ui.add_space(SPACE_6);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::primary_button(ui, "Save macro", Some(Icon::Save), can_save).changed() {
                    save = true;
                }
                ui.add_space(SPACE_2);
                if widgets::secondary_button(ui, "Discard changes", None, !busy).changed() {
                    discard = true;
                }
                ui.add_space(SPACE_2);
                if widgets::secondary_button(ui, "Cancel", None, !busy).changed() {
                    close = true;
                }
            });
        });
        if save && can_save {
            match self.save_editor_macro() {
                Ok(()) => {
                    self.modal_error = None;
                    self.run_macro_transition(next.clone());
                    return false;
                }
                Err(e) => {
                    self.modal_error = Some(e);
                }
            }
        }
        if discard && !busy {
            self.inline_error = None;
            if self.editor_new || self.selected_macro.is_none() {
                self.sync_editor_after_library_change(None);
            } else {
                self.load_editor_from_selection();
            }
            self.modal_error = None;
            self.run_macro_transition(next.clone());
            return false;
        }
        if close {
            self.modal_error = None;
        }
        close
    }

    fn modal_recorder(&mut self, ui: &mut Ui) -> bool {
        let library = self.macros.clone();
        let editor_new = self.editor_new;
        let selected = self.selected_macro;
        let editor_events = self.editor_events.clone();
        let target_label = format!("{}", self.editor_name);
        let Some(rec) = self.recorder.as_mut() else {
            return true;
        };
        let mut stop = false;
        let mut cancel = false;

        ui.label(RichText::new("MACRO · RECORDER").font(mono(TYPE_CAPTION)).color(ACCENT()));
        ui.add_space(SPACE_1);
        ui.label(RichText::new("Record macro").font(display(TYPE_TITLE)).color(TEXT()));
        ui.add_space(SPACE_2);
        ui.add(
            Label::new(
                RichText::new(
                    "Type keys or click inside the capture area. Recording stays in this window; no system hook is installed and nothing is sent to the mouse.",
                )
                .font(body(TYPE_BODY))
                .color(TEXT_SECONDARY()),
            )
            .wrap(),
        );
        ui.add_space(SPACE_3);
        let capture = Frame::new()
            .fill(CODE_BG())
            .stroke(Stroke::new(1.0, mix(BORDER_STRONG(), ACCENT(), 0.45)))
            .corner_radius(CornerRadius::same(RADIUS_MD))
            .inner_margin(Margin::same(SPACE_4 as i8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(112.0);
                ui.vertical_centered(|ui| {
                    ui.add_space(SPACE_4);
                    ui.label(RichText::new("CAPTURE AREA").font(mono(TYPE_CAPTION)).color(ACCENT()));
                    ui.add_space(SPACE_1);
                    ui.label(
                        RichText::new("Type keys or click here")
                            .font(strong(TYPE_BODY))
                            .color(TEXT()),
                    );
                    ui.add(
                        Label::new(
                            RichText::new(
                                "Keyboard keys and left / right / middle mouse clicks. Add modifier steps in the editor.",
                            )
                            .font(body(TYPE_CAPTION))
                            .color(TEXT_SECONDARY()),
                        )
                        .wrap(),
                    );
                });
            });
        let capture_rect = capture.response.rect;
        rec.capture_rect = Some(capture_rect);

        // Consume this frame's input: key events for the whole window and
        // pointer clicks inside the capture area (with their matching release).
        let events = ui.input(|i| i.events.clone());
        let elapsed_ms = rec.base_elapsed_ms + rec.started.elapsed().as_secs_f64() * 1000.0;
        let mut skipped_any = false;
        let mut captured_any = false;
        for event in events {
            match event {
                egui::Event::Key {
                    key,
                    pressed,
                    repeat,
                    ..
                } => {
                    if repeat {
                        continue;
                    }
                    match egui_key_macro_usage(key) {
                        Some(usage) => {
                            if recorder_push_event(
                                rec,
                                &library,
                                editor_new,
                                selected,
                                &editor_events,
                                MACRO_EVENT_KEYBOARD,
                                usage,
                                pressed,
                                elapsed_ms,
                            ) {
                                captured_any = true;
                            }
                        }
                        None => {
                            skipped_any = true;
                        }
                    }
                }
                egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    ..
                } => {
                    let slot = match button {
                        egui::PointerButton::Primary => 0usize,
                        egui::PointerButton::Secondary => 1,
                        egui::PointerButton::Middle => 2,
                        _ => continue,
                    };
                    if pressed {
                        if !capture_rect.contains(pos) || rec.mouse_down[slot] {
                            continue;
                        }
                        if recorder_push_event(
                            rec,
                            &library,
                            editor_new,
                            selected,
                            &editor_events,
                            MACRO_EVENT_MOUSE,
                            (slot + 1) as u8,
                            true,
                            elapsed_ms,
                        ) {
                            rec.mouse_down[slot] = true;
                            captured_any = true;
                        }
                    } else if rec.mouse_down[slot]
                        && recorder_push_event(
                            rec,
                            &library,
                            editor_new,
                            selected,
                            &editor_events,
                            MACRO_EVENT_MOUSE,
                            (slot + 1) as u8,
                            false,
                            elapsed_ms,
                        )
                    {
                        rec.mouse_down[slot] = false;
                        captured_any = true;
                    }
                }
                _ => {}
            }
        }
        if captured_any {
            rec.ignored_hint = None;
        }
        if skipped_any {
            rec.ignored_hint =
                Some("This key is not in the supported table and was skipped".to_string());
        }

        ui.add_space(SPACE_3);
        let captured_total = editor_events.len() + rec.events.len();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Elapsed").font(mono(TYPE_CAPTION)).color(TEXT_MUTED()));
            ui.label(
                RichText::new(format!("{:.1} s", elapsed_ms / 1000.0))
                    .font(strong(TYPE_BODY))
                    .color(TEXT()),
            );
            ui.add_space(SPACE_3);
            ui.label(RichText::new("Captured").font(mono(TYPE_CAPTION)).color(TEXT_MUTED()));
            ui.label(
                RichText::new(format!(
                    "{captured_total} step{}",
                    if captured_total == 1 { "" } else { "s" }
                ))
                .font(strong(TYPE_BODY))
                .color(TEXT()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(
                    Label::new(
                        RichText::new(format!("Target {target_label}"))
                            .font(body(TYPE_CAPTION))
                            .color(TEXT_MUTED()),
                    )
                    .truncate(),
                );
            });
        });
        ui.add_space(SPACE_2);
        if rec.cap_reached {
            inline_note(ui, Icon::Warning, WARNING(), "Macro list size limit reached");
            ui.add_space(SPACE_2);
        }
        if let Some(hint) = rec.ignored_hint.clone() {
            inline_note(ui, Icon::Info, TEXT_SECONDARY(), &hint);
            ui.add_space(SPACE_2);
        }
        if rec.events.is_empty() {
            ui.add(
                Label::new(RichText::new("No steps captured yet.").font(body(TYPE_CAPTION)).color(TEXT_MUTED()))
                    .wrap(),
            );
        } else {
            ui.label(RichText::new("CAPTURED STEPS").font(mono(TYPE_CAPTION)).color(TEXT_MUTED()));
            ui.add_space(SPACE_1);
            Frame::new()
                .fill(SURFACE())
                .stroke(Stroke::new(1.0, BORDER()))
                .corner_radius(CornerRadius::same(RADIUS_SM))
                .inner_margin(Margin::symmetric(SPACE_3 as i8, SPACE_2 as i8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::vertical()
                        .id_salt("recorder-steps")
                        .max_height(112.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for (index, event) in rec.events.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = SPACE_2;
                                    ui.label(
                                        RichText::new(format!("{:02}", index + 1))
                                            .font(mono(TYPE_CAPTION))
                                            .color(TEXT_MUTED()),
                                    );
                                    ui.label(
                                        RichText::new(macro_event_label(event))
                                            .font(strong(TYPE_BODY))
                                            .color(TEXT()),
                                    );
                                    ui.label(
                                        RichText::new(if event.down { "Down" } else { "Up" })
                                            .font(body(TYPE_CAPTION))
                                            .color(TEXT_SECONDARY()),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(format!("+{} ms", event.delay_ms))
                                                .font(mono(TYPE_CAPTION))
                                                .color(TEXT_SECONDARY()),
                                        );
                                    });
                                });
                            }
                        });
                });
        }
        ui.add_space(SPACE_4);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::primary_button(ui, "Stop recording", Some(Icon::Check), true).changed()
                {
                    stop = true;
                }
                ui.add_space(SPACE_2);
                if widgets::secondary_button(ui, "Cancel", None, true).changed() {
                    cancel = true;
                }
            });
        });
        ui.ctx().request_repaint_after(Duration::from_millis(40));

        if stop || cancel {
            let rec = self.recorder.take();
            if stop {
                if let Some(rec) = rec {
                    if !rec.events.is_empty() {
                        let start = self.editor_events.len();
                        self.editor_events.extend(rec.events);
                        self.editor_selected_row = Some(start);
                        self.inline_error = None;
                    }
                }
            }
            self.modal = None;
            self.modal_error = None;
            return false;
        }
        false
    }

    // ---- toast ----------------------------------------------------------

    fn toast_overlay(&mut self, ctx: &Context) {
        let Some(toast) = self.toast.clone() else {
            return;
        };
        if toast.title == "Applied" {
            self.compact_applied_toast(ctx, &toast);
            return;
        }
        let (_, _, accent, icon) = toast.kind.colors();
        let enter = motion::enter(ctx, Id::unique(("toast-enter", toast.serial)), MOTION_BASE);
        let eased = motion::ease_out(enter);
        let slide = (1.0 - eased) * 18.0;
        let mut dismiss = false;
        egui::Area::new(Id::unique("m725-toast"))
            .anchor(Align2::RIGHT_BOTTOM, vec2(-24.0 + slide, -72.0))
            .order(Order::Foreground)
            .interactable(true)
            .show(ctx, |ui| {
                let response = Frame::new()
                    .fill(CARD())
                    .stroke(Stroke::new(1.0, mix(BORDER_STRONG(), accent, 0.45)))
                    .corner_radius(CornerRadius::same(RADIUS_MD))
                    .inner_margin(Margin {
                        left: 16,
                        right: 12,
                        top: 12,
                        bottom: 12,
                    })
                    .shadow(SHADOW_OVERLAY())
                    .show(ui, |ui| {
                        ui.set_max_width(420.0);
                        ui.scope(|ui| {
                            motion::fade(ui, enter, 0.0);
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = SPACE_3;
                                let (icon_rect, _) =
                                    ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                                ui.painter().rect(
                                    icon_rect,
                                    CornerRadius::same(RADIUS_SM),
                                    mix(SURFACE(), accent, 0.10),
                                    Stroke::new(1.0, mix(SURFACE(), accent, 0.5)),
                                    StrokeKind::Inside,
                                );
                                icons::paint_sized(ui.painter(), icon, icon_rect, accent);
                                ui.vertical(|ui| {
                                    ui.set_width(ui.available_width());
                                    ui.spacing_mut().item_spacing.y = SPACE_1;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = SPACE_2;
                                        ui.label(
                                            RichText::new(&toast.title)
                                                .font(strong(TYPE_BODY))
                                                .color(TEXT()),
                                        );
                                        if let Some(stamp) = toast_stamp(&toast.title) {
                                            widgets::stamp(
                                                ui,
                                                stamp,
                                                accent,
                                                mix(SURFACE(), accent, 0.55),
                                                mix(SURFACE(), accent, 0.12),
                                            );
                                        }
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            let close_button =
                                                widgets::icon_button(ui, Icon::Close, true, "Dismiss")
                                                    .on_hover_text("Dismiss");
                                            if close_button.changed() {
                                                dismiss = true;
                                            }
                                        });
                                    });
                                    for line in &toast.lines {
                                        ui.add(
                                            Label::new(
                                                RichText::new(line).font(body(TYPE_BODY)).color(TEXT_SECONDARY()),
                                            )
                                            .wrap(),
                                        );
                                    }
                                });
                            });
                        });
                    });
                let rect = response.response.rect;
                // Accent revision rule and matching top tick.
                ui.painter().rect_filled(
                    Rect::from_min_size(rect.min, vec2(4.0, rect.height())),
                    0,
                    accent,
                );
                ui.painter().rect_filled(
                    Rect::from_min_size(rect.min, vec2(64.0_f32.min(rect.width()), 4.0)),
                    0,
                    accent,
                );
            });
        if dismiss {
            self.toast = None;
        }
    }

    /// Single-word confirmation for a completed Apply: the icon, the word
    /// "Applied", and Dismiss, on one row. Complete worker notes, warnings
    /// included, live only in the hover tooltip.
    fn compact_applied_toast(&mut self, ctx: &Context, toast: &Toast) {
        let (_, _, accent, icon) = toast.kind.colors();
        let enter = motion::enter(ctx, Id::unique(("toast-enter", toast.serial)), MOTION_BASE);
        let eased = motion::ease_out(enter);
        let slide = (1.0 - eased) * 18.0;
        let notes = if toast.detail.is_empty() {
            None
        } else {
            Some(toast.detail.join("\n\n"))
        };
        let mut dismiss = false;
        egui::Area::new(Id::unique("m725-toast"))
            .anchor(Align2::RIGHT_BOTTOM, vec2(-24.0 + slide, -72.0))
            .order(Order::Foreground)
            .interactable(true)
            .show(ctx, |ui| {
                let shown = Frame::new()
                    .fill(CARD())
                    .stroke(Stroke::new(1.0, mix(BORDER_STRONG(), accent, 0.30)))
                    .corner_radius(CornerRadius::same(RADIUS_MD))
                    .inner_margin(Margin {
                        left: 16,
                        right: 8,
                        top: 12,
                        bottom: 12,
                    })
                    .shadow(SHADOW_OVERLAY())
                    .show(ui, |ui| {
                        ui.scope(|ui| {
                            motion::fade(ui, enter, 0.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = SPACE_2;
                                let (icon_rect, icon_response) =
                                    ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                                icons::paint_sized(ui.painter(), icon, icon_rect, accent);
                                if let Some(notes) = &notes {
                                    let _ = icon_response.on_hover_text(notes);
                                }
                                let title = ui.label(
                                    RichText::new(&toast.title)
                                        .font(strong(TYPE_BODY))
                                        .color(TEXT()),
                                );
                                if let Some(notes) = &notes {
                                    let _ = title.on_hover_text(notes);
                                }
                                let close_button =
                                    widgets::icon_button(ui, Icon::Close, true, "Dismiss")
                                        .on_hover_text("Dismiss");
                                if close_button.changed() {
                                    dismiss = true;
                                }
                            });
                        });
                    });
                if let Some(notes) = &notes {
                    let _ = shown.response.on_hover_text(notes);
                }
            });
        if dismiss {
            self.toast = None;
        }
    }

    // ---- developer screenshot hook -------------------------------------

    fn script_tick(&mut self, ctx: &Context) {
        if self.scenario.is_none() || !self.scenario_applied {
            return;
        }
        // A scenario without a screenshot path is just a starting state for
        // interactive exploration; there is nothing to drive frame by frame.
        let Some(path) = self.screenshot_path.clone() else {
            return;
        };
        self.script_frames += 1;
        let settled = self
            .scenario_applied_at
            .map(|at| at.elapsed() >= Duration::from_millis(380))
            .unwrap_or(false);
        if self.script_frames >= 7 && settled && !self.screenshot_requested {
            self.screenshot_requested = true;
            let ctx_done = ctx.clone();
            ctx.request_screenshot(move |image| {
                save_png(&path, &image);
                ctx_done.send_viewport_cmd(egui::ViewportCommand::Close);
            });
        }
        ctx.request_repaint_after(Duration::from_millis(16));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // While the preference is System (or when the OS theme arrives after
        // startup), follow the effective theme without a restart.
        let live_theme = ctx.theme();
        if live_theme != self.appearance {
            theme::apply_effective(&ctx, live_theme);
            self.appearance = live_theme;
        }

        if let Some(toast) = &self.toast {
            if Instant::now() >= toast.expires {
                self.toast = None;
            }
        }
        self.handle_events();
        self.maybe_apply_scenario();

        // Soft vertical silver gradient with a static fine grain, behind every
        // panel. The sidebar paints its own panel fill and grain on top.
        let screen = ctx.content_rect();
        {
            let painter = ctx.layer_painter(egui::LayerId::background());
            theme::paint_page_background(&painter, screen, &ctx);
        }

        egui::Panel::left("m725-nav")
            .resizable(false)
            .exact_size(SIDEBAR_WIDTH)
            .show_separator_line(false)
            .frame(Frame::new().fill(Color32::TRANSPARENT).inner_margin(Margin::same(0)))
            .show(ui, |ui| self.sidebar(ui));
        egui::Panel::bottom("m725-action-bar")
            .resizable(false)
            .frame(Frame::new().fill(PANEL()).inner_margin(Margin {
                left: 24,
                right: 24,
                top: 0,
                bottom: 12,
            }))
            .show(ui, |ui| self.action_bar(ui));
        egui::CentralPanel::default()
            .frame(Frame::new().inner_margin(Margin {
                left: 24,
                right: 24,
                top: 24,
                bottom: 8,
            }))
            .show(ui, |ui| self.central(ui));

        self.modals(&ctx);
        if self.modal.is_none() {
            self.toast_overlay(&ctx);
        }

        self.script_tick(&ctx);
        if self.busy.is_some() || self.battery_pending {
            ctx.request_repaint_after(Duration::from_millis(40));
        }
        if let Some(toast) = &self.toast {
            let now = Instant::now();
            if toast.expires > now {
                ctx.request_repaint_after(toast.expires - now);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Free helpers
// ---------------------------------------------------------------------------

const ABOUT_PAD: f32 = SPACE_6;
const ABOUT_APP_MARK: f32 = 56.0;
const ABOUT_DEV_MEDALLION: f32 = 88.0;
const ABOUT_DEV_PORTRAIT: f32 = 76.0;
const ABOUT_DEV_EYEBROW: &str = "DEVELOPER";
const MAYZEN_PORTRAIT_SIZE: usize = 320;
const MAYZEN_PORTRAIT_PNG: &[u8] = include_bytes!("../assets/mayzen-portrait.png");

/// About columns: a wide identity card and a clamped developer spotlight card
/// separated by one `SPACE_4` gutter. At the 960 px minimum window the content
/// column is 656 px, giving 408 + 232.
fn about_layout(width: f32) -> (f32, f32) {
    let dev_w = (width * 0.34).clamp(232.0, 300.0);
    (width - dev_w - SPACE_4, dev_w)
}

/// First alphanumeric character, uppercased. Fallback for the medallion if the
/// embedded portrait ever fails to decode.
fn developer_monogram(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "?".to_owned())
}

/// Decode the embedded circular portrait once. The PNG carries the whole
/// source frame scaled down with transparent corners, so it paints straight
/// inside the medallion without a runtime circular clip.
fn mayzen_portrait_image() -> Option<&'static egui::ColorImage> {
    static PORTRAIT: OnceLock<Option<egui::ColorImage>> = OnceLock::new();
    PORTRAIT
        .get_or_init(|| {
            let decoded = image::load_from_memory(MAYZEN_PORTRAIT_PNG).ok()?.to_rgba8();
            let size = [decoded.width() as usize, decoded.height() as usize];
            if size != [MAYZEN_PORTRAIT_SIZE, MAYZEN_PORTRAIT_SIZE] {
                return None;
            }
            Some(egui::ColorImage::from_rgba_unmultiplied(size, decoded.as_raw()))
        })
        .as_ref()
}

/// Upload the portrait once per egui context and cache the texture handle in
/// context temp data, mirroring the theme grain texture cache.
fn mayzen_portrait_texture(ctx: &Context) -> Option<TextureHandle> {
    let id = Id::unique("about-mayzen-portrait");
    if let Some(handle) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
        return Some(handle);
    }
    let image = mayzen_portrait_image()?;
    let handle = ctx.load_texture("about-mayzen-portrait", image.clone(), TextureOptions::LINEAR);
    ctx.data_mut(|data| data.insert_temp(id, handle.clone()));
    Some(handle)
}

fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    let alpha = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

/// Soft elliptical glow built from a triangle fan, clipped to `clip`.
fn paint_radial_glow(
    painter: &Painter,
    clip: Rect,
    center: Pos2,
    rx: f32,
    ry: f32,
    color: Color32,
    alpha: f32,
) {
    if rx <= 0.0 || ry <= 0.0 || alpha <= 0.0 {
        return;
    }
    const SEGMENTS: usize = 48;
    let mut mesh = egui::epaint::Mesh::default();
    mesh.colored_vertex(center, with_alpha(color, alpha));
    for index in 0..SEGMENTS {
        let angle = std::f32::consts::TAU * index as f32 / SEGMENTS as f32;
        mesh.colored_vertex(
            pos2(center.x + rx * angle.cos(), center.y + ry * angle.sin()),
            with_alpha(color, 0.0),
        );
    }
    for index in 0..SEGMENTS {
        let next = (index + 1) % SEGMENTS;
        mesh.add_triangle(0, (index + 1) as u32, (next + 1) as u32);
    }
    let clipped = painter.with_clip_rect(clip.intersect(painter.clip_rect()));
    clipped.add(egui::Shape::mesh(mesh));
}

fn arc_points(
    center: Pos2,
    radius: f32,
    start_deg: f32,
    end_deg: f32,
    steps: usize,
) -> Vec<Pos2> {
    (0..=steps)
        .map(|step| {
            let t = step as f32 / steps.max(1) as f32;
            let angle = (start_deg + (end_deg - start_deg) * t).to_radians();
            pos2(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            )
        })
        .collect()
}

/// Height of the left identity card for a given width, measured from the
/// wrapped description and independence note so the right card can match it.
fn about_app_card_height(painter: &Painter, app_w: f32) -> f32 {
    let inner_w = (app_w - ABOUT_PAD * 2.0).max(80.0);
    let description = painter.layout(
        ABOUT_DESCRIPTION.to_owned(),
        body(TYPE_BODY),
        TEXT_SECONDARY(),
        inner_w,
    );
    let note = painter.layout(
        ABOUT_INDEPENDENCE.to_owned(),
        body(TYPE_CAPTION),
        TEXT_MUTED(),
        inner_w,
    );
    ABOUT_PAD
        + ABOUT_APP_MARK
        + SPACE_3
        + description.size().y
        + SPACE_3
        + 1.0
        + SPACE_3
        + note.size().y
        + ABOUT_PAD
}

/// Left About card: painted mark and name, version chip, description, hairline
/// and independence note. A quiet radial halo sits behind the mark and follows
/// the shared 150 ms hover settle.
fn about_app_card(ui: &mut Ui, width: f32, height: f32) {
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let hover_t = motion::progress(
        ui.ctx(),
        response.id.with("about-app-hover"),
        response.hovered(),
        MOTION_FAST,
    );
    let painter = ui.painter().clone();
    let radius = RADIUS_CARD;

    widgets::soft_shadow(&painter, rect, radius, SHADOW_CARD());
    widgets::paint_vertical_gradient(
        &painter,
        rect,
        radius,
        CARD(),
        mix(CARD(), SURFACE(), 0.55),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(1.0, mix(BORDER(), ACCENT(), hover_t * 0.45)),
        StrokeKind::Inside,
    );
    widgets::top_highlight(&painter, rect, radius);

    let content = rect.shrink(ABOUT_PAD);
    let mark = Rect::from_min_size(content.min, vec2(ABOUT_APP_MARK, ABOUT_APP_MARK));
    paint_radial_glow(
        &painter,
        rect,
        mark.center(),
        76.0,
        76.0,
        ACCENT(),
        0.12 + 0.08 * hover_t,
    );
    icons::paint_mark(&painter, mark);

    let title = painter.layout_no_wrap("M725 Control".to_owned(), display(TYPE_TITLE), TEXT());
    let subtitle = painter.layout_no_wrap(
        "Redragon M725-LIT".to_owned(),
        body(TYPE_BODY),
        TEXT_SECONDARY(),
    );
    let text_x = mark.right() + SPACE_4;
    let stack_h = title.size().y + SPACE_1 + subtitle.size().y;
    let stack_y = mark.center().y - stack_h * 0.5;
    painter.galley(pos2(text_x, stack_y), title.clone(), TEXT());
    painter.galley(
        pos2(text_x, stack_y + title.size().y + SPACE_1),
        subtitle,
        TEXT_SECONDARY(),
    );

    let version = painter.layout_no_wrap(
        APP_VERSION.to_owned(),
        mono(TYPE_CAPTION),
        TEXT_SECONDARY(),
    );
    let chip_w = version.size().x + SPACE_6;
    let chip = Rect::from_min_size(
        pos2(content.right() - chip_w, mark.center().y - SPACE_3),
        vec2(chip_w, SPACE_6),
    );
    painter.rect(
        chip,
        CornerRadius::same(RADIUS_CHIP),
        SURFACE(),
        Stroke::new(1.0, BORDER()),
        StrokeKind::Inside,
    );
    painter.galley(
        pos2(
            chip.center().x - version.size().x * 0.5,
            chip.center().y - version.size().y * 0.5,
        ),
        version,
        TEXT_SECONDARY(),
    );

    let inner_w = (width - ABOUT_PAD * 2.0).max(80.0);
    let description = painter.layout(
        ABOUT_DESCRIPTION.to_owned(),
        body(TYPE_BODY),
        TEXT_SECONDARY(),
        inner_w,
    );
    let desc_y = content.top() + ABOUT_APP_MARK + SPACE_3;
    let sep_y = desc_y + description.size().y + SPACE_3;
    painter.galley(
        pos2(content.left(), desc_y),
        description,
        TEXT_SECONDARY(),
    );
    painter.line_segment(
        [
            pos2(content.left(), sep_y + 0.5),
            pos2(content.right(), sep_y + 0.5),
        ],
        Stroke::new(1.0, BORDER()),
    );

    let note = painter.layout(
        ABOUT_INDEPENDENCE.to_owned(),
        body(TYPE_CAPTION),
        TEXT_MUTED(),
        inner_w,
    );
    painter.galley(
        pos2(content.left(), sep_y + 1.0 + SPACE_3),
        note,
        TEXT_MUTED(),
    );

    let a11y = format!(
        "M725 Control, Redragon M725-LIT, version {APP_VERSION}. {ABOUT_DESCRIPTION} {ABOUT_INDEPENDENCE}"
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &a11y));
}

/// Right About card: a centered developer spotlight. The silver medallion
/// carries mayzen's circular portrait, a soft radial halo breathes on a slow
/// 6 s wave and an 80 degree arc orbits slowly around it. Hover brightens the
/// halo/border and pulls the glow toward the pointer; reduced motion freezes
/// the rest pose.
fn about_developer_card(ui: &mut Ui, width: f32, height: f32) {
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let ctx = ui.ctx().clone();
    let hover_t = motion::progress(
        &ctx,
        response.id.with("about-dev-hover"),
        response.hovered(),
        MOTION_FAST,
    );
    let ambient = motion::ambient_time(&ctx);
    let breath = ambient.map(|time| motion::breathe(time, 6.0)).unwrap_or(0.0);
    let orbit_deg = ambient
        .map(|time| (time * 14.0) as f32 % 360.0)
        .unwrap_or(24.0);
    let pointer_shift = if response.hovered() {
        ctx.input(|input| input.pointer.hover_pos())
            .map(|pointer| {
                let nx = ((pointer.x - rect.center().x) / (rect.width() * 0.5).max(1.0))
                    .clamp(-1.0, 1.0);
                let ny = ((pointer.y - rect.center().y) / (rect.height() * 0.5).max(1.0))
                    .clamp(-1.0, 1.0);
                vec2(nx * 8.0 * hover_t, ny * 6.0 * hover_t)
            })
            .unwrap_or(vec2(0.0, 0.0))
    } else {
        vec2(0.0, 0.0)
    };
    let painter = ui.painter().clone();
    let radius = RADIUS_LG;

    widgets::soft_shadow(&painter, rect, radius, SHADOW_CARD());
    widgets::paint_vertical_gradient(
        &painter,
        rect,
        radius,
        mix(CARD(), SURFACE(), 0.22),
        mix(CARD(), SURFACE(), 0.82),
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius),
        Stroke::new(1.0, mix(BORDER(), ACCENT(), 0.12 + hover_t * 0.45)),
        StrokeKind::Inside,
    );
    widgets::top_highlight(&painter, rect, radius);

    let inner_w = (width - ABOUT_PAD * 2.0).max(80.0);
    let eyebrow = painter.layout_no_wrap(
        ABOUT_DEV_EYEBROW.to_owned(),
        strong(TYPE_CAPTION),
        TEXT_MUTED(),
    );
    let name = painter.layout_no_wrap(
        ABOUT_DEVELOPER.to_owned(),
        display(TYPE_TITLE),
        TEXT(),
    );
    let role = painter.layout(
        ABOUT_DEVELOPER_ROLE.to_owned(),
        body(TYPE_BODY),
        TEXT_SECONDARY(),
        inner_w,
    );
    let eyebrow_h = eyebrow.size().y;
    let name_h = name.size().y;
    let block_h = ABOUT_DEV_MEDALLION
        + SPACE_4
        + eyebrow_h
        + SPACE_2
        + name_h
        + SPACE_1
        + role.size().y;
    let block_top = rect.top() + ((rect.height() - block_h) * 0.5).max(SPACE_4);
    let medallion = Rect::from_min_size(
        pos2(rect.center().x - ABOUT_DEV_MEDALLION * 0.5, block_top),
        vec2(ABOUT_DEV_MEDALLION, ABOUT_DEV_MEDALLION),
    );
    let avatar = medallion.center();

    paint_radial_glow(
        &painter,
        rect,
        avatar + pointer_shift,
        width * 0.62 + 10.0 * breath + 18.0 * hover_t,
        112.0 + 8.0 * breath + 12.0 * hover_t,
        ACCENT(),
        0.10 + 0.06 * breath + 0.10 * hover_t,
    );

    painter.circle_stroke(
        avatar,
        ABOUT_DEV_MEDALLION * 0.5 + 11.0,
        Stroke::new(
            1.0,
            with_alpha(ACCENT(), 0.10 + 0.07 * breath + 0.08 * hover_t),
        ),
    );
    let orbit_start = -70.0 + orbit_deg;
    let arc = arc_points(avatar, ABOUT_DEV_MEDALLION * 0.5 + 11.0, orbit_start, orbit_start + 80.0, 40);
    painter.add(egui::Shape::line(
        arc,
        Stroke::new(1.5, with_alpha(ACCENT_INK(), 0.55 + 0.25 * hover_t)),
    ));
    let end_angle = (orbit_start + 80.0).to_radians();
    painter.circle_filled(
        pos2(
            avatar.x + (ABOUT_DEV_MEDALLION * 0.5 + 11.0) * end_angle.cos(),
            avatar.y + (ABOUT_DEV_MEDALLION * 0.5 + 11.0) * end_angle.sin(),
        ),
        2.0,
        with_alpha(ACCENT_INK(), 0.85),
    );

    widgets::soft_shadow(&painter, medallion, 44, SHADOW_MARK());
    widgets::paint_vertical_gradient(
        &painter,
        medallion,
        44,
        METAL_TOP(),
        METAL_BOTTOM(),
    );
    painter.rect_stroke(
        medallion,
        CornerRadius::same(44),
        Stroke::new(1.0, METAL_BORDER()),
        StrokeKind::Inside,
    );
    if let Some(portrait) = mayzen_portrait_texture(&ctx) {
        let portrait_rect =
            Rect::from_center_size(avatar, vec2(ABOUT_DEV_PORTRAIT, ABOUT_DEV_PORTRAIT));
        painter.image(
            portrait.id(),
            portrait_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        painter.circle_stroke(
            avatar,
            ABOUT_DEV_PORTRAIT * 0.5,
            Stroke::new(1.0, with_alpha(METAL_INK(), 0.55)),
        );
    } else {
        painter.circle_stroke(
            avatar,
            35.0,
            Stroke::new(1.0, with_alpha(METAL_INK(), 0.16)),
        );
        painter.text(
            avatar,
            Align2::CENTER_CENTER,
            developer_monogram(ABOUT_DEVELOPER),
            display(TYPE_TITLE),
            METAL_INK(),
        );
    }
    painter.add(egui::Shape::line(
        arc_points(avatar, 39.0, 205.0, 330.0, 20),
        Stroke::new(1.2, HIGHLIGHT()),
    ));

    let eyebrow_y = medallion.bottom() + SPACE_4;
    let group_w = SPACE_1 + SPACE_2 + eyebrow.size().x;
    let group_x = rect.center().x - group_w * 0.5;
    let tick = Rect::from_min_size(
        pos2(group_x, eyebrow_y + (eyebrow_h - SPACE_3) * 0.5),
        vec2(SPACE_1, SPACE_3),
    );
    painter.rect_filled(tick, CornerRadius::same(2), ACCENT());
    painter.galley(
        pos2(group_x + SPACE_1 + SPACE_2, eyebrow_y),
        eyebrow,
        TEXT_MUTED(),
    );

    let name_y = eyebrow_y + eyebrow_h + SPACE_2;
    painter.galley(
        pos2(rect.center().x - name.size().x * 0.5, name_y),
        name,
        TEXT(),
    );

    let role_y = name_y + name_h + SPACE_1;
    painter.galley(
        pos2(rect.center().x - role.size().x * 0.5, role_y),
        role,
        TEXT_SECONDARY(),
    );

    let a11y = format!("Developer: {ABOUT_DEVELOPER}. {ABOUT_DEVELOPER_ROLE}.");
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &a11y));
}

/// Short physical names for the six callouts on the Overview hero.
const OVERVIEW_PRIMARY_NAMES: [&str; 6] = ["Left", "Middle", "Right", "Forward", "Back", "DPI"];

/// The six physical buttons the app edits and lists (records 0-5: Left,
/// Middle, Right, Forward, Back, DPI cycle). Records 6 and 7 hold unknown
/// factory codes (`0xA03000`, `0xA03100`) and stay hidden and untouched in the
/// 42-record key-map block; records 8-41 are empty on this mouse.
const BUTTON_RECORD_COUNT: usize = 6;

/// Rows the Buttons page lists: records 0-5 plus any non-empty extra records
/// from 8..41. Records 6 and 7 are never shown or edited.
fn button_records(keymap: &KeyMapBlock, previous: &KeyMapBlock) -> Vec<usize> {
    let mut records: Vec<usize> = (0..BUTTON_RECORD_COUNT.min(KEYMAP_RECORDS)).collect();
    for record in 8..KEYMAP_RECORDS {
        if keymap.code(record).unwrap_or(0) != 0 || previous.code(record).unwrap_or(0) != 0 {
            records.push(record);
        }
    }
    records
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OverviewCallout {
    name: &'static str,
    action: String,
}

/// Read-only summary of the current draft and saved state for the Overview
/// page. Pure so the data shown by the dashboard is testable without a window.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OverviewData {
    active_stage: usize,
    active_dpi: Option<u32>,
    active_rgb: Option<[u8; 3]>,
    polling_hz: Option<u16>,
    debounce_ms: Option<u16>,
    callouts: Vec<OverviewCallout>,
    assigned_primary: usize,
    backup_count: usize,
    profile_count: usize,
}

fn overview_data(
    draft: &Draft,
    library: &[Macro],
    backups: &[BackupEntry],
    profiles: &[ProfileEntry],
) -> OverviewData {
    let active_stage = draft.active_preset_index() as usize;
    let active = if active_stage < PRESET_COUNT {
        draft.preset(active_stage).ok()
    } else {
        None
    };
    let callouts = OVERVIEW_PRIMARY_NAMES
        .iter()
        .enumerate()
        .map(|(record, name)| OverviewCallout {
            name,
            action: code_display_with_library(
                draft.keymap().code(record).unwrap_or(0),
                library,
            ),
        })
        .collect();
    let assigned_primary = (0..BUTTON_RECORD_COUNT.min(KEYMAP_RECORDS))
        .filter(|&record| draft.keymap().code(record).unwrap_or(0) != 0)
        .count();
    OverviewData {
        active_stage,
        active_dpi: active.and_then(|preset| preset.dpi),
        active_rgb: active.map(|preset| preset.rgb),
        polling_hz: draft.polling().map(|rate| rate.hz()),
        debounce_ms: draft.debounce().map(|debounce| debounce.ms()),
        callouts,
        assigned_primary,
        backup_count: backups.iter().filter(|entry| entry.readable).count(),
        profile_count: profiles.iter().filter(|entry| entry.readable).count(),
    }
}

fn overview_active_value(data: &OverviewData) -> String {
    data.active_dpi
        .map(|dpi| format!("{} DPI", model::format_thousands(dpi)))
        .unwrap_or_else(|| "Unknown".to_string())
}

fn overview_active_caption(data: &OverviewData) -> String {
    match (data.active_dpi, data.active_rgb) {
        (Some(_), Some(rgb)) => format!(
            "Dpi{} · {}",
            data.active_stage + 1,
            model::rgb_hex(rgb)
        ),
        _ => "Stage unavailable".to_string(),
    }
}

fn overview_polling_value(data: &OverviewData) -> String {
    data.polling_hz
        .map(|hz| format!("{} Hz", model::format_thousands(hz as u32)))
        .unwrap_or_else(|| "Unknown".to_string())
}

fn overview_polling_caption(data: &OverviewData) -> String {
    data.debounce_ms
        .map(|ms| format!("{ms} ms debounce"))
        .unwrap_or_else(|| "Debounce unknown".to_string())
}

/// The write-template bytes always read back as 0x00, so that note is benign
/// and keeps the success accent. Every note still lives in the tooltip.
fn apply_warning_is_benign(warning: &str) -> bool {
    warning.to_ascii_lowercase().contains("write-template")
}

/// Single-word applied confirmation: a success/warning kind for the accent,
/// and the complete worker notes for the hover tooltip. No extra copy shown.
fn compact_apply_feedback(report: &ApplyReport) -> (CalloutKind, Vec<String>) {
    let mut detail = Vec::new();
    if report.settings_applied {
        detail.push("Settings were written and read back from the mouse.".to_string());
    }
    if report.keymap_applied && matches!(report.keymap_verdict, Some(KeymapReadbackVerdict::Exact)) {
        detail.push("Button map was written and read back.".to_string());
    }
    if let Some(bytes) = report.macro_uploaded {
        detail.push(format!("Macro list uploaded ({bytes} bytes)."));
    }
    detail.extend(report.warnings.iter().cloned());

    let kind = if report.warnings.iter().any(|w| !apply_warning_is_benign(w)) {
        CalloutKind::Warning
    } else {
        CalloutKind::Success
    };
    (kind, detail)
}

fn truncate_text_to_width(painter: &Painter, text: &str, font: &FontId, max_width: f32) -> String {
    let measure = |candidate: &str| {
        painter
            .layout_no_wrap(candidate.to_string(), font.clone(), Color32::WHITE)
            .size()
            .x
    };
    if measure(text) <= max_width {
        return text.to_string();
    }
    let mut kept = String::new();
    for ch in text.chars() {
        let mut candidate = kept.clone();
        candidate.push(ch);
        candidate.push('…');
        if measure(&candidate) > max_width {
            break;
        }
        kept.push(ch);
    }
    kept.push('…');
    kept
}

/// Shared card surface for Overview: 12px radius, 1px border, quiet ambient
/// shadow and top highlight. Clickable cards animate fill and border on hover.
fn paint_overview_surface(
    painter: &Painter,
    rect: Rect,
    hover_t: f32,
    pressed: bool,
    focused: bool,
) {
    if !pressed {
        widgets::soft_shadow(painter, rect, RADIUS_CARD, SHADOW_CARD());
    }
    let fill = if pressed {
        SURFACE_ACTIVE()
    } else {
        mix(CARD(), SURFACE_HOVER(), hover_t * 0.9)
    };
    let border = if focused {
        ACCENT_INK()
    } else {
        mix(BORDER(), ACCENT(), hover_t * 0.6)
    };
    painter.rect(
        rect,
        CornerRadius::same(RADIUS_CARD),
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    widgets::top_highlight(painter, rect, RADIUS_CARD);
    if focused {
        widgets::focus_ring(painter, rect, RADIUS_CARD);
    }
}

fn paint_mouse_badge(painter: &Painter, center: Pos2, number: usize) {
    let badge = Rect::from_center_size(center, vec2(20.0, 20.0));
    widgets::soft_shadow(painter, badge, 10, SHADOW_BUTTON());
    widgets::paint_vertical_gradient(painter, badge, 10, METAL_TOP(), METAL_BOTTOM());
    painter.rect_stroke(
        badge,
        CornerRadius::same(10),
        Stroke::new(1.0, METAL_BORDER()),
        StrokeKind::Inside,
    );
    painter.text(
        center,
        Align2::CENTER_CENTER,
        format!("{number:02}"),
        mono(TYPE_CAPTION),
        METAL_INK(),
    );
}

/// Top-down mouse drawn from primitives: brushed body, split buttons, scroll
/// wheel, side tabs, active-stage LED strip, and six silver number badges that
/// key into the callout list beside it.
fn paint_overview_mouse(painter: &Painter, region: Rect, active_rgb: Option<[u8; 3]>) {
    let center = pos2(region.center().x, region.top() + 78.0);
    let body = Rect::from_center_size(center, vec2(96.0, 150.0));
    let body_border = mix(BORDER(), BORDER_STRONG(), 0.65);
    let body_top = mix(CARD(), SURFACE(), 0.65);
    let body_bottom = mix(SURFACE(), CODE_BG(), 0.55);
    let seam = mix(body_border, body_bottom, 0.30);

    // Side tabs sit behind the body and carry the two thumb buttons.
    for offset in [99.0_f32, 121.0_f32] {
        let tab = Rect::from_min_size(
            pos2(body.left() - 8.0, body.top() + offset - 9.0),
            vec2(20.0, 18.0),
        );
        painter.rect(
            tab,
            CornerRadius::same(6),
            SURFACE(),
            Stroke::new(1.0, mix(BORDER(), body_border, 0.55)),
            StrokeKind::Inside,
        );
    }

    widgets::paint_vertical_gradient(painter, body, 44, body_top, body_bottom);
    painter.rect_stroke(
        body,
        CornerRadius::same(44),
        Stroke::new(1.2, body_border),
        StrokeKind::Inside,
    );
    widgets::top_highlight(painter, body, 44);

    let split_y = body.top() + 52.0;
    painter.line_segment(
        [
            pos2(body.left() + 7.0, split_y),
            pos2(body.right() - 7.0, split_y),
        ],
        Stroke::new(1.0, seam),
    );
    painter.line_segment(
        [
            pos2(body.center().x, body.top() + 7.0),
            pos2(body.center().x, split_y),
        ],
        Stroke::new(1.0, seam),
    );

    let wheel = Rect::from_center_size(pos2(body.center().x, body.top() + 26.0), vec2(10.0, 28.0));
    widgets::paint_vertical_gradient(painter, wheel, 5, METAL_TOP(), METAL_BOTTOM());
    painter.rect_stroke(
        wheel,
        CornerRadius::same(5),
        Stroke::new(1.0, METAL_BORDER()),
        StrokeKind::Inside,
    );
    painter.line_segment(
        [
            pos2(wheel.center().x, wheel.top() + 5.0),
            pos2(wheel.center().x, wheel.bottom() - 5.0),
        ],
        Stroke::new(1.0, mix(METAL_BORDER(), METAL_INK(), 0.35)),
    );

    if let Some([r, g, b]) = active_rgb {
        let led_color = Color32::from_rgb(r, g, b);
        let led = Rect::from_center_size(pos2(body.center().x, body.top() + 137.0), vec2(34.0, 4.0));
        painter.rect(
            led,
            CornerRadius::same(2),
            led_color,
            Stroke::new(1.0, mix(BORDER_STRONG(), led_color, 0.35)),
            StrokeKind::Inside,
        );
    }

    let badge_positions = [
        pos2(body.left() + 23.0, body.top() + 29.0),
        pos2(body.center().x, body.top() + 27.0),
        pos2(body.right() - 23.0, body.top() + 29.0),
        pos2(body.left() + 3.0, body.top() + 99.0),
        pos2(body.left() + 3.0, body.top() + 121.0),
        pos2(body.center().x, body.top() + 69.0),
    ];
    for (record, center) in badge_positions.into_iter().enumerate() {
        paint_mouse_badge(painter, center, record + 1);
    }
}

/// Read-only Overview hero: section eyebrow, connected pill, six numbered
/// button callouts with current actions, and the painted mouse.
/// Eyebrow text in the hero card; shared by its painter and the battery
/// chip's width budget so the two cannot drift apart.
const HERO_EYEBROW: &str = "BUTTON MAP";

fn overview_hero_card(
    ui: &mut Ui,
    width: f32,
    height: f32,
    data: &OverviewData,
    link: Option<LinkKind>,
    battery: Option<&BatteryUi>,
) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter();
    paint_overview_surface(painter, rect, 0.0, false, false);
    let pad = CARD_PADDING as f32;
    let content = rect.shrink(pad);

    let tick = Rect::from_min_size(pos2(content.left(), content.top() + 4.0), vec2(4.0, 16.0));
    painter.rect_filled(tick, CornerRadius::same(2), ACCENT());
    painter.text(
        pos2(content.left() + 12.0, content.top() + 12.0),
        Align2::LEFT_CENTER,
        HERO_EYEBROW,
        strong(TYPE_CAPTION),
        TEXT(),
    );

    let pill_text = connected_pill_text(link);
    let text_width = painter
        .layout_no_wrap(pill_text.clone(), strong(TYPE_CAPTION), SUCCESS())
        .size()
        .x;
    let pill_width = 10.0 + 6.0 + 6.0 + text_width + 10.0;
    let pill = Rect::from_min_size(
        pos2(content.right() - pill_width, content.top()),
        vec2(pill_width, 24.0),
    );
    painter.rect(
        pill,
        CornerRadius::same(RADIUS_CHIP),
        mix(CARD(), SUCCESS_SOFT(), 0.85),
        Stroke::new(1.0, mix(SUCCESS_SOFT(), SUCCESS(), 0.35)),
        StrokeKind::Inside,
    );
    painter.circle_filled(pos2(pill.left() + 13.0, pill.center().y), 3.0, SUCCESS());
    painter.text(
        pos2(pill.left() + 22.0, pill.center().y),
        Align2::LEFT_CENTER,
        pill_text.as_str(),
        strong(TYPE_CAPTION),
        SUCCESS(),
    );

    let mut battery_chip: Option<Rect> = None;
    if let Some(battery) = battery {
        let eyebrow_right = content.left()
            + 12.0
            + painter
                .layout_no_wrap(HERO_EYEBROW.into(), strong(TYPE_CAPTION), TEXT())
                .size()
                .x;
        let chip_left_limit = eyebrow_right + SPACE_2;
        let available = (pill.left() - SPACE_2) - chip_left_limit;
        let label = battery_chip_label(battery, available, &|text| {
            painter
                .layout_no_wrap(text.to_owned(), strong(TYPE_BODY), TEXT())
                .size()
                .x
        });
        if let Some(label) = label {
            let text_width = painter
                .layout_no_wrap(label.clone(), strong(TYPE_BODY), TEXT())
                .size()
                .x;
            let chip_width = battery_chip_width(text_width);
            let chip = Rect::from_min_size(
                pos2(pill.left() - SPACE_2 - chip_width, content.top()),
                vec2(chip_width, BATTERY_CHIP_HEIGHT),
            );
            battery_chip = Some(chip);
            painter.rect(
                chip,
                CornerRadius::same(RADIUS_CHIP),
                SURFACE(),
                Stroke::new(1.0, BORDER_STRONG()),
                StrokeKind::Inside,
            );
            let charge_color = battery_charge_color(battery);
            let icon_rect = Rect::from_center_size(
                pos2(
                    chip.left() + BATTERY_CHIP_PAD_X + BATTERY_ICON_SIZE * 0.5,
                    chip.center().y,
                ),
                vec2(BATTERY_ICON_SIZE, BATTERY_ICON_SIZE),
            );
            let text_color = match battery {
                BatteryUi::Reading(_) => TEXT(),
                BatteryUi::Unavailable(_) => TEXT_MUTED(),
            };
            if battery_chip_uses_bolt(battery, &label) {
                icons::paint(
                    painter,
                    Icon::Bolt,
                    icon_rect,
                    charge_color,
                    BATTERY_ICON_STROKE,
                );
            } else {
                icons::paint_battery(
                    painter,
                    icon_rect,
                    text_color,
                    battery_fill_percent(battery),
                    charge_color,
                    BATTERY_ICON_SIZE,
                    BATTERY_ICON_STROKE,
                );
            }
            painter.text(
                pos2(icon_rect.right() + BATTERY_ICON_GAP, chip.center().y),
                Align2::LEFT_CENTER,
                label.as_str(),
                strong(TYPE_BODY),
                text_color,
            );
        }
        let tooltip = battery_tooltip(battery);
        let pointer = ui.input(|i| i.pointer.hover_pos());
        if pointer_over_chip(battery_chip, pointer) {
            response = response.on_hover_text(tooltip.clone());
        }
        let a11y = format!("{pill_text}. {tooltip}");
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &a11y));
    }

    let rows_top = content.top() + 36.0;
    let mouse_region = Rect::from_min_max(pos2(content.right() - 152.0, rows_top), content.max);
    let label_width = (content.width() - 152.0 - SPACE_2).max(196.0);
    let action_max_width = (label_width - 92.0).max(60.0);
    for (index, callout) in data.callouts.iter().take(6).enumerate() {
        let y_center = rows_top + index as f32 * 26.0 + 13.0;
        painter.text(
            pos2(content.left(), y_center),
            Align2::LEFT_CENTER,
            format!("{:02}", index + 1),
            mono(TYPE_CAPTION),
            TEXT_MUTED(),
        );
        painter.text(
            pos2(content.left() + 28.0, y_center),
            Align2::LEFT_CENTER,
            callout.name,
            strong(TYPE_BODY),
            TEXT(),
        );
        let action = truncate_text_to_width(
            painter,
            &callout.action,
            &body(TYPE_CAPTION),
            action_max_width,
        );
        painter.text(
            pos2(content.left() + label_width, y_center),
            Align2::RIGHT_CENTER,
            action,
            body(TYPE_CAPTION),
            TEXT_SECONDARY(),
        );
    }

    paint_overview_mouse(painter, mouse_region, data.active_rgb);
    response
}

/// Clickable Summary card: mono-like uppercase eyebrow, 24px value, caption
/// with an optional LED dot, and a leading-right arrow. 110px tall.
fn overview_action_card(
    ui: &mut Ui,
    width: f32,
    height: f32,
    eyebrow: &str,
    value: &str,
    caption: &str,
    dot: Option<Color32>,
    a11y: &str,
) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let focused = response.has_focus();
    let hover_t = motion::progress(ui.ctx(), response.id.with("overview-hover"), hovered, MOTION_FAST);
    let painter = ui.painter().clone();
    paint_overview_surface(&painter, rect, hover_t, pressed, focused);

    let pad = CARD_PADDING as f32;
    let eyebrow_y = rect.top() + pad + 8.0;
    painter.text(
        pos2(rect.left() + pad, eyebrow_y),
        Align2::LEFT_CENTER,
        eyebrow,
        strong(TYPE_CAPTION),
        TEXT_SECONDARY(),
    );
    let arrow_center = pos2(
        rect.right() - pad - icons::ICON_SIZE * 0.5,
        eyebrow_y,
    );
    icons::paint_sized(
        &painter,
        Icon::ArrowRight,
        Rect::from_center_size(arrow_center, vec2(icons::ICON_SIZE, icons::ICON_SIZE)),
        mix(TEXT_MUTED(), TEXT(), hover_t),
    );
    painter.text(
        pos2(rect.left() + pad, rect.top() + pad + 24.0),
        Align2::LEFT_TOP,
        value,
        display(TYPE_TITLE),
        TEXT(),
    );
    let caption_x = if let Some(dot) = dot {
        painter.circle_filled(
            pos2(rect.left() + pad + 4.0, rect.bottom() - pad - 8.0),
            4.0,
            dot,
        );
        rect.left() + pad + 14.0
    } else {
        rect.left() + pad
    };
    painter.text(
        pos2(caption_x, rect.bottom() - pad),
        Align2::LEFT_BOTTOM,
        caption,
        body(TYPE_CAPTION),
        TEXT_SECONDARY(),
    );

    response = response.on_hover_cursor(CursorIcon::PointingHand);
    let activated = response.clicked()
        || (response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space)));
    if activated {
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, a11y));
    response
}

/// Clickable link card with a 40px icon tile, eyebrow, value and caption. 88px tall.
fn overview_link_card(
    ui: &mut Ui,
    width: f32,
    height: f32,
    icon: Icon,
    eyebrow: &str,
    value: &str,
    caption: &str,
    a11y: &str,
) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let focused = response.has_focus();
    let hover_t = motion::progress(ui.ctx(), response.id.with("overview-hover"), hovered, MOTION_FAST);
    let painter = ui.painter().clone();
    paint_overview_surface(&painter, rect, hover_t, pressed, focused);

    let pad = CARD_PADDING as f32;
    let tile = Rect::from_min_size(pos2(rect.left() + pad, rect.top() + 24.0), vec2(40.0, 40.0));
    painter.rect(
        tile,
        CornerRadius::same(RADIUS_SM),
        mix(SURFACE(), ACCENT_SOFT(), hover_t * 0.55),
        Stroke::new(1.0, mix(BORDER(), ACCENT_BORDER(), hover_t)),
        StrokeKind::Inside,
    );
    widgets::top_highlight(&painter, tile, RADIUS_SM);
    icons::paint_sized(
        &painter,
        icon,
        Rect::from_center_size(tile.center(), vec2(icons::ICON_SIZE, icons::ICON_SIZE)),
        mix(TEXT_SECONDARY(), ACCENT_INK(), hover_t),
    );

    let text_x = tile.right() + SPACE_3;
    painter.text(
        pos2(text_x, rect.top() + pad),
        Align2::LEFT_TOP,
        eyebrow,
        strong(TYPE_CAPTION),
        TEXT_SECONDARY(),
    );
    let arrow_left = rect.right() - pad - icons::ICON_SIZE;
    let max_value_width = (arrow_left - SPACE_2 - text_x).max(48.0);
    let value = truncate_text_to_width(&painter, value, &strong(TYPE_BODY), max_value_width);
    painter.text(
        pos2(text_x, rect.top() + pad + 16.0),
        Align2::LEFT_TOP,
        value,
        strong(TYPE_BODY),
        TEXT(),
    );
    painter.text(
        pos2(text_x, rect.top() + pad + 36.0),
        Align2::LEFT_TOP,
        caption,
        body(TYPE_CAPTION),
        TEXT_MUTED(),
    );
    let arrow_center = pos2(
        rect.right() - pad - icons::ICON_SIZE * 0.5,
        rect.center().y,
    );
    icons::paint_sized(
        &painter,
        Icon::ArrowRight,
        Rect::from_center_size(arrow_center, vec2(icons::ICON_SIZE, icons::ICON_SIZE)),
        mix(TEXT_MUTED(), TEXT(), hover_t),
    );

    response = response.on_hover_cursor(CursorIcon::PointingHand);
    let activated = response.clicked()
        || (response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space)));
    if activated {
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, a11y));
    response
}

/// Stage `page`'s factory defaults in the draft. DPI presets, Performance and
/// Buttons reset their own settings only; Backups has no settings of its own,
/// so its reset stages the whole mouse's defaults. Overview is read-only.
fn restore_page_defaults(draft: &mut Draft, page: Page) -> Result<(), String> {
    match page {
        Page::Overview | Page::About | Page::Macros => Ok(()),
        Page::Presets => draft.restore_preset_defaults(),
        Page::Performance => draft.restore_performance_defaults(),
        Page::Buttons => draft.restore_button_defaults(),
        Page::Backups => draft.restore_all_defaults(),
    }
}

/// Hover copy for the page header's "Restore defaults" button.
fn page_defaults_hover(page: Page) -> &'static str {
    match page {
        Page::Overview => "Overview is read-only. Use Restore app defaults in the sidebar to \
            stage factory defaults for the whole mouse.",
        Page::Presets => "Load the factory DPI presets (400 / 800 / 1,600 / 2,400 / 4,000 DPI \
            with their original LED colours, all enabled, Dpi3 active) as pending changes. \
            Nothing is written until Apply.",
        Page::Performance => "Load the factory polling rate (500 Hz), debounce (8 ms) and \
            sleep timers (3 / 10 / 3 / 10 min) as pending changes. Nothing is written until Apply.",
        Page::Buttons => "Load the original button map as pending changes. Nothing is written \
            until Apply.",
        Page::Macros => "Macros are stored locally and have no factory defaults. Use the Macros \
            page to create, edit or delete them.",
        Page::Backups => "Load factory defaults for DPI presets, Performance and Buttons as \
            pending changes. Nothing is written until Apply.",
        Page::About => "About has no mouse settings to restore.",
    }
}

/// Profiles can only be saved from the last read/applied state: a snapshot
/// must be loaded, no device operation may be running, and no pending draft
/// edits may exist (otherwise the saved state would silently omit them).
fn can_save_profile(has_snapshot: bool, busy: bool, pending: bool) -> bool {
    has_snapshot && !busy && !pending
}

/// Suggested default name for "Copy" of a saved profile: `<name> copy`,
/// shortened only when the source name is near the 40-character limit.
fn copy_name_suggestion(name: &str) -> String {
    let suffix = " copy";
    let budget = profile_store::PROFILE_MAX_NAME_CHARS.saturating_sub(suffix.chars().count());
    let base: String = name.trim().chars().take(budget).collect();
    // Trim first so truncation never leaves a trailing space before "copy".
    let mut base = base.trim_end().to_string();
    if base.trim().is_empty() {
        base = "Profile".to_string();
    }
    format!("{base}{suffix}")
}

/// Label shown in restore dialogs for a profile source.
fn profile_restore_label(name: &str) -> String {
    format!("Profile \"{name}\"")
}

/// Title for a polling-rate row; 1000 Hz reads as `"1,000 Hz"`.
fn polling_title(rate: PollingRate) -> String {
    format!("{} Hz", model::format_thousands(rate.hz() as u32))
}

/// Menu label for one sleep timeout option.
fn sleep_option_text(option: SleepOption) -> String {
    format!("{} min", option.minutes)
}

/// Selected text for a sleep timer field: listed values use their option
/// label; a raw value outside the field's original list is shown as preserved.
fn sleep_selected_text(field: SleepField, raw: u8) -> String {
    match sleep_options(field)
        .iter()
        .find(|option| option.minutes == raw)
    {
        Some(option) => sleep_option_text(*option),
        None => format!("Unlisted value {raw} min (preserved)"),
    }
}

/// Selected text for a record whose code is zero or decodable: `"Unassigned"`
/// for zero, otherwise the plain action label. Unknown and macro codes stay
/// on the read-only Preserved path and never use this label. Kept for the
/// library-free unit tests; the app always uses the library-aware variant.
#[cfg(test)]
fn action_selected_label(code: u32) -> String {
    if code == 0 {
        return "Unassigned".to_string();
    }
    model::key_action_display(code)
}

/// Selected text for a record's chooser with the local macro library: macro
/// references show `Macro <name> · <release>` (or the not-in-library form);
/// everything else matches [`action_selected_label`].
fn action_selected_label_with_library(code: u32, library: &[Macro]) -> String {
    if code == 0 {
        return "Unassigned".to_string();
    }
    model::key_action_display_with_library(code, library)
}

/// One entry in the Buttons action chooser. Fixed actions are concrete;
/// [`ActionChoice::Fire`] and [`ActionChoice::Keyboard`] are single entries
/// that switch the row to that kind and leave the timing / key / modifiers to
/// the inline editors shown under the row. [`ActionChoice::Macro`] carries the
/// local library index and is applied with `Draft::set_macro_assignment`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActionChoice {
    Action(KeyAction),
    Fire,
    Keyboard,
    Macro(usize),
}

impl ActionChoice {
    /// Label shown inside the chooser. Fire and Keyboard stay plain words; the
    /// row's own selected text still shows the full action (e.g.
    /// `Fire 25 ms / 4 keys`, `Keyboard Ctrl + Shift + Z`). Macro entries
    /// show the stored macro's name through [`ActionChoice::label_with_library`].
    #[cfg(test)]
    fn label(self) -> String {
        self.label_with_library(&[])
    }

    fn label_with_library(self, library: &[Macro]) -> String {
        match self {
            ActionChoice::Action(action) => action_display(action),
            ActionChoice::Fire => "Fire".to_string(),
            ActionChoice::Keyboard => "Keyboard".to_string(),
            ActionChoice::Macro(index) => library
                .get(index)
                .map(|m| m.name.clone())
                .unwrap_or_else(|| format!("Macro #{}", index + 1)),
        }
    }

    /// True when this entry covers the row's current code, including macro
    /// references (which do not decode through `KeyAction`).
    fn is_selected_for_code(self, code: u32, _library: &[Macro]) -> bool {
        match self {
            ActionChoice::Macro(index) => {
                decode_macro_ref(code).map(|r| r.index as usize) == Some(index)
            }
            other => other.is_selected(decode_key_action(code)),
        }
    }

    /// True when this entry covers the row's current action. The single Fire
    /// entry covers every Fire timing and the single Keyboard entry covers
    /// every keyboard key/modifier combination.
    fn is_selected(self, decoded: Option<KeyAction>) -> bool {
        match (self, decoded) {
            (ActionChoice::Action(action), Some(current)) => action == current,
            (ActionChoice::Fire, Some(KeyAction::Fire { .. }))
            | (ActionChoice::Keyboard, Some(KeyAction::Keyboard { .. })) => true,
            _ => false,
        }
    }

    /// Concrete action written when this entry is picked. Re-picking Fire or
    /// Keyboard on a row that already is one keeps its timing / key /
    /// modifiers; switching a different action to Fire or Keyboard starts
    /// from the captured defaults (`Fire 50 ms / 2 keys`, `Keyboard A`), which
    /// the inline editors then adjust. Macro entries are handled separately
    /// through `Draft::set_macro_assignment` and never call this.
    fn resolve(self, decoded: Option<KeyAction>) -> KeyAction {
        match self {
            ActionChoice::Action(action) => action,
            ActionChoice::Fire => match decoded {
                Some(current @ KeyAction::Fire { .. }) => current,
                _ => KeyAction::Fire { interval_ms: 50, count: 2 },
            },
            ActionChoice::Keyboard => match decoded {
                Some(current @ KeyAction::Keyboard { .. }) => current,
                _ => KeyAction::Keyboard {
                    modifiers: KeyboardModifiers::from_bits(0)
                        .expect("zero modifier bits are valid"),
                    key: keyboard_key_by_name("a")
                        .expect("captured keyboard key must be in the curated table"),
                },
            },
            ActionChoice::Macro(_) => {
                unreachable!("macro entries are applied through Draft::set_macro_assignment")
            }
        }
    }
}

/// Ordered action groups offered by the Buttons chooser with an empty macro
/// library (the Macro group is present with no entries so the chooser can show
/// its empty-state hint). Used by the library-free unit tests; the app calls
/// [`action_groups_with_library`] directly.
#[cfg(test)]
fn action_groups() -> Vec<(&'static str, Vec<ActionChoice>)> {
    action_groups_with_library(&[])
}

/// Ordered action groups offered by the Buttons chooser: mouse/DPI actions,
/// single Fire and Keyboard entries (details edited inline on the row),
/// multimedia, system, Office keys in the original app's dropdown order, and
/// a final Macro group listing every stored macro by index.
fn action_groups_with_library(library: &[Macro]) -> Vec<(&'static str, Vec<ActionChoice>)> {
    use ActionChoice::Action;
    let fixed = |action: FixedAction| Action(KeyAction::Fixed(action));
    let mut groups = vec![
        (
            "Mouse & DPI",
            vec![
                fixed(FixedAction::LeftClick),
                fixed(FixedAction::MiddleClick),
                fixed(FixedAction::RightClick),
                fixed(FixedAction::Back),
                fixed(FixedAction::Forward),
                fixed(FixedAction::DpiPlus),
                fixed(FixedAction::DpiMinus),
                fixed(FixedAction::DpiCycle),
            ],
        ),
        ("Fire keys", vec![ActionChoice::Fire]),
        ("Keyboard", vec![ActionChoice::Keyboard]),
        (
            "Multimedia",
            vec![
                fixed(FixedAction::OpenPlayer),
                fixed(FixedAction::PlayPause),
                fixed(FixedAction::Stop),
                fixed(FixedAction::PreTrack),
                fixed(FixedAction::NextTrack),
                fixed(FixedAction::VolumeMinus),
                fixed(FixedAction::VolumePlus),
                fixed(FixedAction::Mute),
                fixed(FixedAction::WwwHome),
                fixed(FixedAction::WwwRefresh),
                fixed(FixedAction::WwwStop),
                fixed(FixedAction::WwwBack),
                fixed(FixedAction::WwwForward),
                fixed(FixedAction::WwwFavorites),
                fixed(FixedAction::WwwSearch),
                fixed(FixedAction::MyComputer),
                fixed(FixedAction::Calculator),
                fixed(FixedAction::Email),
            ],
        ),
        (
            "System Function",
            vec![
                fixed(FixedAction::Sleep),
                fixed(FixedAction::WakeUp),
                fixed(FixedAction::Power),
            ],
        ),
        (
            "Office Key",
            vec![
                fixed(FixedAction::Open),
                fixed(FixedAction::New),
                fixed(FixedAction::Undo),
                fixed(FixedAction::Save),
                fixed(FixedAction::Copy),
                fixed(FixedAction::Cut),
                fixed(FixedAction::Paste),
                fixed(FixedAction::Find),
                fixed(FixedAction::SelectAll),
                fixed(FixedAction::ZoomOut),
                fixed(FixedAction::ZoomIn),
            ],
        ),
    ];
    let macros = library
        .iter()
        .enumerate()
        .map(|(index, _)| ActionChoice::Macro(index))
        .collect();
    groups.push(("Macro", macros));
    groups
}

/// The curated keyboard table grouped for the inline key chooser, preserving
/// table order inside each group: letters, digits, editing/symbols, and
/// function/navigation keys.
fn keyboard_key_groups() -> Vec<(&'static str, Vec<KeyboardKey>)> {
    let mut groups: Vec<(&'static str, Vec<KeyboardKey>)> = vec![
        ("Letters A-Z", Vec::new()),
        ("Digits 0-9", Vec::new()),
        ("Editing & symbols", Vec::new()),
        ("Function & navigation", Vec::new()),
        ("Number pad", Vec::new()),
        ("International & extra", Vec::new()),
    ];
    for &key in KEYBOARD_KEYS {
        let group = match key.usage {
            0x04..=0x1D => 0,
            0x1E..=0x27 => 1,
            0x28..=0x39 => 2,
            0x3A..=0x53 => 3,
            0x54..=0x63 => 4,
            _ => 5,
        };
        groups[group].1.push(key);
    }
    groups
}

/// Pending edit counts per sidebar page, in `Page::ALL` order, without a
/// macro library (no pending macro-list upload).
///
/// Settings-area edits are split between the Presets page (stage fields and
/// the active stage) and Performance (everything else: polling rate, debounce
/// and sleep timers), so a polling change never shows a badge on DPI presets.
/// Overview and About are read-only/static and never carry a pending badge.
fn pending_counts(draft: &Draft) -> [usize; 7] {
    pending_counts_with_library(draft, &[], &[])
}

/// Pending edit counts per sidebar page with the local macro library. The
/// Macros page carries one pending item when a macro-list upload is pending
/// (the library payload changed and the draft key map references a macro).
fn pending_counts_with_library(
    draft: &Draft,
    library: &[Macro],
    applied_library: &[Macro],
) -> [usize; 7] {
    let mut preset_fields = 0usize;
    for index in 0..PRESET_COUNT {
        if let (Ok(preset), Ok(base)) = (draft.preset(index), draft.base_preset(index)) {
            if preset.enabled_raw != base.enabled_raw {
                preset_fields += 1;
            }
            if preset.dpi_encoded != base.dpi_encoded {
                preset_fields += 1;
            }
            if preset.rgb != base.rgb {
                preset_fields += 1;
            }
        }
    }
    if draft.active_preset_index() != draft.base_active_preset_index() {
        preset_fields += 1;
    }
    let review = draft.review_with_library(library);
    let settings_total = review
        .changes
        .iter()
        .filter(|c| c.area == ChangeArea::Settings)
        .count();
    let buttons = review
        .changes
        .iter()
        .filter(|c| c.area == ChangeArea::Buttons)
        .count();
    let presets = preset_fields.min(settings_total);
    let performance = settings_total - presets;
    let macros = usize::from(draft.macro_upload_pending(library, applied_library));
    [0, presets, performance, buttons, macros, 0, 0]
}

/// True when two release modes are the same chooser entry (every
/// `Repeat(n)` shares the `Stop after the specified number of times` entry).
fn macro_release_same_variant(a: MacroRelease, b: MacroRelease) -> bool {
    matches!(
        (a, b),
        (MacroRelease::Regular, MacroRelease::Regular)
            | (MacroRelease::ReleaseStop, MacroRelease::ReleaseStop)
            | (MacroRelease::PressDown, MacroRelease::PressDown)
            | (MacroRelease::ReleaseImmediately, MacroRelease::ReleaseImmediately)
            | (MacroRelease::Repeat(_), MacroRelease::Repeat(_))
    )
}

/// Release chooser label: the original app's five combo labels, with every
/// `Repeat(n)` sharing `Stop after the specified number of times` (the rate
/// itself is shown in the adjacent numeric input).
fn macro_release_combo_label(release: MacroRelease) -> String {
    match release {
        MacroRelease::Repeat(_) => "Stop after the specified number of times".to_string(),
        other => other.label(),
    }
}

/// Step-editor label for a key/button: the four left modifiers get plain
/// `Ctrl` / `Shift` / `Alt` / `Win` labels; everything else uses the protocol
/// event label.
fn macro_editor_event_label(event: &MacroEvent) -> String {
    match (event.code, event.button) {
        (MACRO_EVENT_KEYBOARD, 0xE0) => "Ctrl".to_string(),
        (MACRO_EVENT_KEYBOARD, 0xE1) => "Shift".to_string(),
        (MACRO_EVENT_KEYBOARD, 0xE2) => "Alt".to_string(),
        (MACRO_EVENT_KEYBOARD, 0xE3) => "Win".to_string(),
        _ => macro_event_label(event),
    }
}

/// Kinds offered by the step editor's key/button chooser, grouped: mouse
/// buttons, the four specific left-modifier keys (0xE0..=0xE3), then the
/// curated keyboard table groups. Each entry is `(type code, button byte,
/// label)`.
fn macro_key_choice_groups() -> Vec<(&'static str, Vec<(u8, u8, String)>)> {
    let mut groups: Vec<(&'static str, Vec<(u8, u8, String)>)> = Vec::new();
    groups.push((
        "Mouse buttons",
        [1u8, 2, 3]
            .into_iter()
            .map(|button| {
                let event = MacroEvent::mouse(0, button, true);
                (MACRO_EVENT_MOUSE, button, macro_editor_event_label(&event))
            })
            .collect(),
    ));
    groups.push((
        "Modifiers",
        [0xE0u8, 0xE1, 0xE2, 0xE3]
            .into_iter()
            .map(|usage| {
                let event = MacroEvent::key(0, usage, true);
                (MACRO_EVENT_KEYBOARD, usage, macro_editor_event_label(&event))
            })
            .collect(),
    ));
    for (title, keys) in keyboard_key_groups() {
        groups.push((
            title,
            keys.into_iter()
                .map(|key| (MACRO_EVENT_KEYBOARD, key.usage, key.label.to_string()))
                .collect(),
        ));
    }
    groups
}

/// Map an egui key to the USB HID keyboard usage recorded in macro events
/// (curated table usages, modifier usages, or `None` when the key is outside
/// the supported table and is skipped with the ignored-key hint).
fn egui_key_macro_usage(key: Key) -> Option<u8> {
    let usage = match key {
        Key::A => 0x04,
        Key::B => 0x05,
        Key::C => 0x06,
        Key::D => 0x07,
        Key::E => 0x08,
        Key::F => 0x09,
        Key::G => 0x0A,
        Key::H => 0x0B,
        Key::I => 0x0C,
        Key::J => 0x0D,
        Key::K => 0x0E,
        Key::L => 0x0F,
        Key::M => 0x10,
        Key::N => 0x11,
        Key::O => 0x12,
        Key::P => 0x13,
        Key::Q => 0x14,
        Key::R => 0x15,
        Key::S => 0x16,
        Key::T => 0x17,
        Key::U => 0x18,
        Key::V => 0x19,
        Key::W => 0x1A,
        Key::X => 0x1B,
        Key::Y => 0x1C,
        Key::Z => 0x1D,
        Key::Num1 => 0x1E,
        Key::Num2 => 0x1F,
        Key::Num3 => 0x20,
        Key::Num4 => 0x21,
        Key::Num5 => 0x22,
        Key::Num6 => 0x23,
        Key::Num7 => 0x24,
        Key::Num8 => 0x25,
        Key::Num9 => 0x26,
        Key::Num0 => 0x27,
        Key::Enter => 0x28,
        Key::Escape => 0x29,
        Key::Backspace => 0x2A,
        Key::Tab => 0x2B,
        Key::Space => 0x2C,
        Key::Minus => 0x2D,
        Key::Equals | Key::Plus => 0x2E,
        Key::OpenBracket => 0x2F,
        Key::CloseBracket => 0x30,
        Key::Backslash => 0x31,
        Key::Semicolon => 0x33,
        Key::Quote => 0x34,
        Key::Backtick => 0x35,
        Key::Comma => 0x36,
        Key::Period => 0x37,
        Key::Slash => 0x38,
        Key::CapsLock => 0x39,
        Key::F1 => 0x3A,
        Key::F2 => 0x3B,
        Key::F3 => 0x3C,
        Key::F4 => 0x3D,
        Key::F5 => 0x3E,
        Key::F6 => 0x3F,
        Key::F7 => 0x40,
        Key::F8 => 0x41,
        Key::F9 => 0x42,
        Key::F10 => 0x43,
        Key::F11 => 0x44,
        Key::F12 => 0x45,
        Key::PrintScreen => 0x46,
        Key::ScrollLock => 0x47,
        Key::Pause => 0x48,
        Key::Insert => 0x49,
        Key::Home => 0x4A,
        Key::PageUp => 0x4B,
        Key::Delete => 0x4C,
        Key::End => 0x4D,
        Key::PageDown => 0x4E,
        Key::ArrowRight => 0x4F,
        Key::ArrowLeft => 0x50,
        Key::ArrowDown => 0x51,
        Key::ArrowUp => 0x52,
        Key::NumLock => 0x53,
        Key::IntlBackslash => 0x64,
        Key::Menu => 0x65,
        // Modifier usages (left and right halves).
        Key::ControlLeft => 0xE0,
        Key::ShiftLeft => 0xE1,
        Key::AltLeft => 0xE2,
        Key::SuperLeft => 0xE3,
        Key::ControlRight => 0xE4,
        Key::ShiftRight => 0xE5,
        Key::AltRight => 0xE6,
        Key::SuperRight => 0xE7,
        _ => return None,
    };
    // Defensive: only accept usages the protocol validates for macro events.
    validate_macro_event(&MacroEvent::key(0, usage, true))
        .ok()
        .map(|()| usage)
}

/// Candidate library with the editor's events substituted into the selected
/// macro (or appended as a new macro). `None` when the library is full or the
/// selection is stale.
fn macro_editor_candidate(
    library: &[Macro],
    editor_new: bool,
    selected: Option<usize>,
    events: &[MacroEvent],
) -> Option<Vec<Macro>> {
    let mut lib = library.to_vec();
    if editor_new || selected.is_none() {
        if lib.len() >= macro_store::MACRO_MAX_COUNT {
            return None;
        }
        lib.push(Macro {
            guid: String::new(),
            name: String::new(),
            events: events.to_vec(),
        });
    } else if let Some(index) = selected {
        let entry = lib.get_mut(index)?;
        entry.events = events.to_vec();
    }
    Some(lib)
}

/// True when the editor's events still build a valid whole-library payload
/// within the 512-byte cap.
fn recorder_events_fit(
    library: &[Macro],
    editor_new: bool,
    selected: Option<usize>,
    events: &[MacroEvent],
) -> bool {
    macro_editor_candidate(library, editor_new, selected, events)
        .and_then(|lib| build_macro_payload(&lib).ok())
        .is_some()
}

/// Why the editor's steps cannot be saved/uploaded, if they cannot.
fn macro_editor_payload_error(
    library: &[Macro],
    editor_new: bool,
    selected: Option<usize>,
    events: &[MacroEvent],
) -> Option<String> {
    if (editor_new || selected.is_none()) && library.len() >= macro_store::MACRO_MAX_COUNT {
        return Some(format!(
            "The library already has {} macros; delete one before adding another.",
            macro_store::MACRO_MAX_COUNT
        ));
    }
    let lib = macro_editor_candidate(library, editor_new, selected, events)?;
    build_macro_payload(&lib)
        .err()
        .map(|e| format!("The macro list cannot be uploaded: {e}"))
}

/// Append one captured event to the recorder, measuring its delay from the
/// previous captured event (or recording start). Returns false and sets
/// `cap_reached` when the candidate whole-library payload would exceed the
/// safety cap or otherwise fail validation. Pure enough to unit test.
fn recorder_push_event(
    rec: &mut RecorderState,
    library: &[Macro],
    editor_new: bool,
    selected: Option<usize>,
    editor_events: &[MacroEvent],
    code: u8,
    button: u8,
    down: bool,
    elapsed_ms: f64,
) -> bool {
    if rec.cap_reached {
        return false;
    }
    let delay = ((elapsed_ms - rec.last_event_elapsed_ms).round().max(0.0))
        .min(f64::from(u16::MAX)) as u16;
    let event = MacroEvent {
        delay_ms: delay,
        code,
        button,
        down,
    };
    let mut candidate_events = Vec::with_capacity(editor_events.len() + rec.events.len() + 1);
    candidate_events.extend_from_slice(editor_events);
    candidate_events.extend_from_slice(&rec.events);
    candidate_events.push(event);
    if !recorder_events_fit(library, editor_new, selected, &candidate_events) {
        rec.cap_reached = true;
        return false;
    }
    rec.events.push(event);
    rec.last_event_elapsed_ms = elapsed_ms;
    true
}

/// Display label for a record's secondary code line with the local macro
/// library: macro references show `Macro <name> · <release>`, supported
/// actions use the plain action label, unknown/unsupported codes keep the
/// `0xNNNNNN (unknown)` style.
fn code_display_with_library(code: u32, library: &[Macro]) -> String {
    if code == 0 {
        "Unassigned".to_string()
    } else if let Some(display) = macro_ref_display(code, library) {
        display
    } else {
        code_display_or_unknown(code)
    }
}

fn with_column<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let available = ui.available_width();
    let width = available.min(CONTENT_WIDTH);
    let pad = ((available - width) * 0.5).max(0.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(pad);
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.x = SPACE_2;
            add(ui)
        })
        .inner
    })
    .inner
}

fn sidebar_item(ui: &mut Ui, page: Page, active: bool, pending: usize) -> Response {
    let width = ui.available_width();
    let (rect, mut response) =
        ui.allocate_exact_size(vec2(width, CONTROL_HEIGHT), Sense::click());
    let hovered = response.hovered();
    let focused = response.has_focus();
    let hover_t = motion::progress(ui.ctx(), response.id.with("nav-hover"), hovered, MOTION_FAST);
    let select_t = motion::progress(
        ui.ctx(),
        response.id.with("nav-select"),
        active,
        MOTION_FAST,
    );

    let radius = RADIUS_BUTTON;
    let idle = mix(SIDEBAR(), SURFACE_HOVER(), hover_t);
    let painter = ui.painter();
    if select_t > 0.01 {
        if select_t > 0.5 {
            widgets::soft_shadow(painter, rect, radius, SHADOW_BUTTON());
        }
        let top = mix(idle, METAL_TOP(), select_t);
        let bottom = mix(idle, METAL_BOTTOM(), select_t);
        widgets::paint_vertical_gradient(painter, rect, radius, top, bottom);
        painter.rect_stroke(
            rect,
            CornerRadius::same(radius),
            Stroke::new(1.0, mix(BORDER(), METAL_BORDER(), select_t)),
            StrokeKind::Inside,
        );
        if select_t > 0.99 {
            widgets::top_highlight(painter, rect, radius);
        }
    } else if hover_t > 0.01 {
        let hot = SURFACE_HOVER();
        painter.rect_filled(
            rect,
            CornerRadius::same(radius),
            Color32::from_rgba_unmultiplied(
                hot.r(),
                hot.g(),
                hot.b(),
                (hover_t * 255.0).round() as u8,
            ),
        );
    }
    let fg = mix(
        mix(TEXT_SECONDARY(), TEXT(), hover_t),
        METAL_INK(),
        select_t,
    );
    if focused {
        widgets::focus_ring(painter, rect, radius);
    }
    let icon_rect = Rect::from_center_size(
        pos2(rect.left() + 24.0, rect.center().y),
        vec2(icons::ICON_SIZE, icons::ICON_SIZE),
    );
    icons::paint_sized(painter, page.icon(), icon_rect, fg);
    painter.text(
        pos2(rect.left() + 44.0, rect.center().y),
        Align2::LEFT_CENTER,
        page.nav_label(),
        strong(TYPE_BODY),
        fg,
    );

    if pending > 0 {
        let badge_size = 24.0;
        let badge = Rect::from_center_size(
            pos2(
                rect.right() - SPACE_2 - badge_size * 0.5,
                rect.center().y,
            ),
            vec2(badge_size, badge_size),
        );
        let (badge_fill, badge_stroke, badge_fg) = if active {
            (METAL_INK(), METAL_INK(), METAL_TOP())
        } else {
            (
                ACCENT_SOFT(),
                mix(ACCENT_SOFT(), ACCENT(), 0.30),
                ACCENT_INK(),
            )
        };
        painter.rect(
            badge,
            CornerRadius::same(RADIUS_CHIP),
            badge_fill,
            Stroke::new(1.0, badge_stroke),
            StrokeKind::Inside,
        );
        painter.text(
            badge.center(),
            Align2::CENTER_CENTER,
            pending.to_string(),
            mono(TYPE_CAPTION),
            badge_fg,
        );
    }

    response = response.on_hover_cursor(CursorIcon::PointingHand);
    let activated = response.clicked()
        || (response.has_focus()
            && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space)));
    if activated {
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, active, page.nav_label()));
    response
}

/// One DPI stage as a crisp instrument card: a mono eyebrow and value, the
/// factory default underneath, a quiet LED dot in the stage colour and a
/// silver border plus active dot on the selected stage. Keyboard focus draws a
/// clear ring. The card keeps the RadioButton role and its `DpiN` name.
fn stage_station(
    ui: &mut Ui,
    index: usize,
    selected: bool,
    width: f32,
    readout: &str,
    default_readout: &str,
    rgb: [u8; 3],
    stage_enabled: bool,
) -> Response {
    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, 104.0), sense);
    let hovered = enabled && response.hovered();
    let focused = enabled && response.has_focus();
    let hover_t = motion::progress(ui.ctx(), response.id.with("stage-hover"), hovered, MOTION_FAST);
    let select_t = motion::progress(
        ui.ctx(),
        response.id.with("stage-select"),
        selected,
        MOTION_FAST,
    );

    let fill = if !enabled {
        mix(PANEL(), CARD(), 0.45)
    } else if !stage_enabled {
        mix(PANEL(), CARD(), 0.55)
    } else {
        mix(
            mix(CARD(), SURFACE(), hover_t),
            ACCENT_SOFT(),
            select_t * 0.9,
        )
    };
    let border = if focused {
        ACCENT_INK()
    } else if !enabled {
        BORDER()
    } else {
        mix(
            mix(BORDER(), BORDER_STRONG(), hover_t * 0.85),
            ACCENT(),
            select_t,
        )
    };
    let radius = RADIUS_CARD;
    let led = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
    let painter = ui.painter();
    widgets::soft_shadow(painter, rect, radius, SHADOW_CARD());
    painter.rect(
        rect,
        CornerRadius::same(radius),
        fill,
        Stroke::new(if focused || select_t > 0.5 { 2.0 } else { 1.0 }, border),
        StrokeKind::Inside,
    );
    if focused {
        widgets::focus_ring(painter, rect, radius);
    }

    let text_x = rect.left() + SPACE_4;
    let label_color = if enabled && stage_enabled {
        mix(TEXT_SECONDARY(), ACCENT_INK(), select_t)
    } else {
        TEXT_DISABLED()
    };
    let eyebrow_y = rect.top() + 20.0;
    painter.text(
        pos2(text_x, eyebrow_y),
        Align2::LEFT_CENTER,
        format!("DPI {}", index + 1),
        mono(TYPE_CAPTION),
        label_color,
    );

    // Readout: one 24px mono value on every stage. The eyebrow already names
    // the unit, so the value alone fits "10,000" inside the narrowest card at
    // the 960x640 minimum window.
    let value_color = if enabled && stage_enabled {
        TEXT()
    } else {
        TEXT_DISABLED()
    };
    let value_pos = pos2(text_x, rect.top() + 32.0);
    let value_galley = painter.layout_no_wrap(readout.to_owned(), mono(TYPE_TITLE), value_color);
    painter.galley(value_pos, value_galley, value_color);

    // Factory default value sits quietly under the current readout so the
    // original value is visible even before any edit.
    painter.text(
        pos2(text_x, rect.top() + 82.0),
        Align2::LEFT_CENTER,
        format!("Default {default_readout}"),
        mono(TYPE_CAPTION),
        if enabled && stage_enabled {
            TEXT_MUTED()
        } else {
            TEXT_DISABLED()
        },
    );

    // Stage LED dot and the active marker share the eyebrow baseline.
    if enabled && stage_enabled {
        let led_center = pos2(rect.right() - 32.0, eyebrow_y);
        painter.circle_filled(led_center, 4.0, led);
    }
    if select_t > 0.01 {
        let dot_center = pos2(rect.right() - 16.0, eyebrow_y);
        let dot_color = if enabled {
            mix(BORDER(), ACCENT(), select_t)
        } else {
            BORDER()
        };
        painter.circle_filled(dot_center, 4.0, dot_color);
    }

    if enabled {
        response = response.on_hover_cursor(CursorIcon::PointingHand);
        let activated = response.clicked()
            || (response.has_focus()
                && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)));
        if activated {
            response.mark_changed();
        }
    }
    response.widget_info(|| {
        WidgetInfo::selected(
            Role::RadioButton,
            enabled,
            selected,
            format!("Dpi{}", index + 1),
        )
    });
    response
}

/// Raised entry surface with a flush left rail for the index number.
fn entry_frame(fill: Color32, border: Color32) -> Frame {
    // The left rail is flush with the card edge, so the left margin is zero
    // and the rail itself carries the index with its own centred padding.
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin {
            left: 0,
            right: CARD_PADDING,
            top: SPACE_3 as i8,
            bottom: SPACE_3 as i8,
        })
}

/// Reserves the left rail's index slot inside an entry's top row. The number
/// itself is painted by [`paint_entry_rail`] once the entry's full height is
/// known, so it sits above the rail strip instead of being covered by it.
fn rail_index(ui: &mut Ui, width: f32, height: f32, _text: &str, _font: FontId, _color: Color32) {
    let _ = ui.allocate_exact_size(vec2(width, height), Sense::hover());
}

/// Paints the recessed left rail shared by DPI stages, sleep entries, button
/// records, profiles, and backups: a tinted strip, divider, state bar, and the
/// two-digit index centered in the strip.
fn paint_entry_rail(
    painter: &egui::Painter,
    rect: Rect,
    rail_width: f32,
    rail_color: Color32,
    divider: Color32,
    index: &str,
    font: FontId,
    index_color: Color32,
) {
    let strip = Rect::from_min_max(
        pos2(rect.left() + 1.0, rect.top() + 1.0),
        pos2(rect.left() + rail_width, rect.bottom() - 1.0),
    );
    painter.rect_filled(
        strip,
        CornerRadius {
            nw: RADIUS_CARD.saturating_sub(1),
            sw: RADIUS_CARD.saturating_sub(1),
            ne: 0,
            se: 0,
        },
        mix(SIDEBAR(), rail_color, 0.07),
    );
    painter.line_segment(
        [
            pos2(rect.left() + rail_width, rect.top() + 1.0),
            pos2(rect.left() + rail_width, rect.bottom() - 1.0),
        ],
        Stroke::new(1.0, divider),
    );
    let bar = Rect::from_min_max(
        pos2(rect.left() + 1.0, rect.top() + 1.0),
        pos2(rect.left() + 5.0, rect.bottom() - 1.0),
    );
    painter.rect_filled(bar, CornerRadius::same(1), rail_color);
    painter.text(
        pos2(rect.left() + (1.0 + rail_width) * 0.5, rect.center().y),
        Align2::CENTER_CENTER,
        index,
        font,
        index_color,
    );
}

/// True for pages that own factory defaults. Overview is read-only and About
/// is static, so neither shows a page reset.
fn has_page_defaults(page: Page) -> bool {
    matches!(
        page,
        Page::Presets | Page::Performance | Page::Buttons | Page::Backups
    )
}

/// Foot of every non-static page: on editing pages a hairline, the page-scoped
/// `Restore defaults` button with a quiet staged-changes caption, then the
/// colophon. Returns true when the reset button was clicked.
fn page_footer(ui: &mut Ui, page: Page, can_restore: bool) -> bool {
    let mut restore_clicked = false;
    if has_page_defaults(page) {
        ui.add_space(SPACE_6);
        widgets::hairline(ui);
        ui.add_space(SPACE_4);
        ui.horizontal(|ui| {
            restore_clicked = widgets::ghost_button(
                ui,
                "Restore defaults",
                Some(Icon::Restore),
                can_restore,
            )
            .on_hover_text(page_defaults_hover(page))
            .changed();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new("Stages page defaults · nothing is written until Apply")
                        .font(body(TYPE_CAPTION))
                        .color(TEXT_MUTED()),
                );
            });
        });
    }
    sheet_colophon(ui, page);
    restore_clicked
}

/// Quiet foot of each page: product line on the left, version on the right.
fn sheet_colophon(ui: &mut Ui, _page: Page) {
    ui.add_space(SPACE_6);
    widgets::hairline(ui);
    ui.add_space(SPACE_2);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("M725 Control · Redragon M725-LIT")
                .font(mono(TYPE_CAPTION))
                .color(TEXT_MUTED()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(APP_VERSION).font(mono(TYPE_CAPTION)).color(TEXT_MUTED()));
        });
    });
}

/// Short stamped word shown beside a toast title.
fn toast_stamp(title: &str) -> Option<&'static str> {
    if title.starts_with("Applied") || title == "Changes applied" {
        Some("APPLIED")
    } else if title.ends_with("saved") {
        Some("SAVED")
    } else if title.contains("deleted") {
        Some("DELETED")
    } else {
        Some("NOTES")
    }
}

fn note_result(result: Result<(), String>, inline_error: &mut Option<String>) {
    match result {
        Ok(()) => *inline_error = None,
        Err(e) => *inline_error = Some(e),
    }
}

fn error_line(ui: &mut Ui, text: &str) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_2;
        let (rect, _) = ui.allocate_exact_size(vec2(icons::ICON_SIZE, 24.0), Sense::hover());
        let icon_rect = Rect::from_center_size(
            pos2(rect.center().x, rect.top() + 10.0),
            vec2(icons::ICON_SIZE, icons::ICON_SIZE),
        );
        icons::paint_sized(ui.painter(), Icon::Error, icon_rect, ERROR());
        ui.add(Label::new(RichText::new(text).font(body(TYPE_BODY)).color(ERROR())).wrap());
    });
}

fn inline_note(ui: &mut Ui, icon: Icon, color: Color32, text: &str) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_2;
        let (rect, _) = ui.allocate_exact_size(vec2(icons::ICON_SIZE, 24.0), Sense::hover());
        let icon_rect = Rect::from_center_size(
            pos2(rect.center().x, rect.top() + 10.0),
            vec2(icons::ICON_SIZE, icons::ICON_SIZE),
        );
        icons::paint_sized(ui.painter(), icon, icon_rect, color);
        ui.add(Label::new(RichText::new(text).font(body(TYPE_BODY)).color(TEXT_SECONDARY())).wrap());
    });
}

fn bullet_line(ui: &mut Ui, text: &str) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_2;
        let (rect, _) = ui.allocate_exact_size(vec2(8.0, 24.0), Sense::hover());
        ui.painter()
            .circle_filled(pos2(rect.center().x, rect.top() + 10.0), 2.0, TEXT_MUTED());
        ui.add(Label::new(RichText::new(text).font(body(TYPE_BODY)).color(TEXT_SECONDARY())).wrap());
    });
}

fn code_display_or_unknown(code: u32) -> String {
    if code == 0 {
        "Unassigned".to_string()
    } else if decode_key_action(code).is_some() {
        model::key_action_display(code)
    } else {
        format!("0x{code:06X} (unknown)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use m725_protocol::{encode_key_action, encode_macro_ref, MacroRef, MACRO_PAYLOAD_MAX};

    fn test_macro(name: &str, events: Vec<MacroEvent>) -> Macro {
        Macro {
            guid: format!("test-guid-{name}"),
            name: name.to_string(),
            events,
        }
    }

    fn baseline_snapshot() -> Snapshot {
        let backup = Backup::from_text(include_str!(
            "../../../captures/live-backup-2026-12-25.txt"
        ))
        .expect("embedded baseline backup must parse");
        Snapshot {
            settings: backup.settings,
            keymap: backup.keymap,
            descriptor: backup.descriptor,
        }
    }

    #[test]
    fn connection_labels_distinguish_usb_and_receiver() {
        assert_eq!(link_label(LinkKind::Wired), "USB cable");
        assert_eq!(link_label(LinkKind::Receiver), "2.4 GHz receiver");
        assert_eq!(
            connected_pill_text(Some(LinkKind::Wired)),
            "Connected · USB cable"
        );
        assert_eq!(
            connected_pill_text(Some(LinkKind::Receiver)),
            "Connected · 2.4 GHz receiver"
        );
        assert_eq!(connected_pill_text(None), "Mouse connected");
    }

    #[test]
    fn battery_chip_text_tooltip_and_fill_cover_all_states() {
        let reading = |percent, power| BatteryUi::Reading(BatteryReading { percent, power });
        assert_eq!(battery_chip_text(&reading(98, PowerState::NotCharging)), "98%");
        assert_eq!(
            battery_tooltip(&reading(98, PowerState::NotCharging)),
            "Battery 98%, not charging"
        );
        assert_eq!(
            battery_fill_percent(&reading(98, PowerState::NotCharging)),
            Some(98)
        );

        assert_eq!(
            battery_chip_text(&reading(98, PowerState::Charging)),
            "98% · charging"
        );
        assert_eq!(
            battery_tooltip(&reading(98, PowerState::Charging)),
            "Battery 98%, charging"
        );

        assert_eq!(
            battery_chip_text(&reading(100, PowerState::FullyCharged)),
            "100% · fully charged"
        );
        assert_eq!(
            battery_tooltip(&reading(100, PowerState::FullyCharged)),
            "Battery 100%, fully charged"
        );
        assert_eq!(
            battery_fill_percent(&reading(100, PowerState::FullyCharged)),
            Some(100)
        );

        assert_eq!(battery_chip_text(&reading(0, PowerState::NotCharging)), "0%");
        assert_eq!(battery_fill_percent(&reading(0, PowerState::NotCharging)), Some(0));

        let unavailable = BatteryUi::Unavailable("timed out waiting for a matching device reply".into());
        assert_eq!(battery_chip_text(&unavailable), "—");
        assert_eq!(
            battery_tooltip(&unavailable),
            "Battery level unavailable: timed out waiting for a matching device reply"
        );
        assert_eq!(battery_fill_percent(&unavailable), None);
    }

    #[test]
    fn battery_chip_falls_back_to_percent_then_hides_when_narrow() {
        let charging = BatteryUi::Reading(BatteryReading {
            percent: 98,
            power: PowerState::Charging,
        });
        let measure = |text: &str| text.chars().count() as f32 * 8.0;
        // chip width = 12 + 22 + 8 + measure(text) + 12
        // "98% · charging" (14 chars) -> 166; "98%" -> 78; "—" -> 62.
        assert_eq!(
            battery_chip_label(&charging, 200.0, &measure).as_deref(),
            Some("98% · charging")
        );
        assert_eq!(
            battery_chip_label(&charging, 166.0, &measure).as_deref(),
            Some("98% · charging")
        );
        assert_eq!(battery_chip_label(&charging, 165.0, &measure).as_deref(), Some("98%"));
        assert_eq!(battery_chip_label(&charging, 78.0, &measure).as_deref(), Some("98%"));
        assert_eq!(battery_chip_label(&charging, 77.0, &measure), None);

        let unavailable = BatteryUi::Unavailable("timed out".into());
        assert_eq!(battery_chip_label(&unavailable, 62.0, &measure).as_deref(), Some("—"));
        assert_eq!(battery_chip_label(&unavailable, 61.0, &measure), None);
    }

    #[test]
    fn compact_charging_chip_uses_a_bolt_icon() {
        let charging = BatteryUi::Reading(BatteryReading {
            percent: 98,
            power: PowerState::Charging,
        });
        assert!(!battery_chip_uses_bolt(&charging, "98% · charging"));
        assert!(battery_chip_uses_bolt(&charging, "98%"));

        let fully_charged = BatteryUi::Reading(BatteryReading {
            percent: 100,
            power: PowerState::FullyCharged,
        });
        assert!(!battery_chip_uses_bolt(&fully_charged, "100%"));

        let not_charging = BatteryUi::Reading(BatteryReading {
            percent: 98,
            power: PowerState::NotCharging,
        });
        assert!(!battery_chip_uses_bolt(&not_charging, "98%"));

        let unavailable = BatteryUi::Unavailable("timed out".into());
        assert!(!battery_chip_uses_bolt(&unavailable, "—"));
    }

    #[test]
    fn battery_charge_color_moves_from_success_to_warning_and_error() {
        let reading = |percent, power| BatteryUi::Reading(BatteryReading { percent, power });
        assert_eq!(
            battery_charge_color(&reading(100, PowerState::NotCharging)),
            SUCCESS()
        );
        assert_eq!(
            battery_charge_color(&reading(31, PowerState::NotCharging)),
            SUCCESS()
        );
        assert_eq!(
            battery_charge_color(&reading(30, PowerState::NotCharging)),
            WARNING()
        );
        assert_eq!(
            battery_charge_color(&reading(16, PowerState::NotCharging)),
            WARNING()
        );
        assert_eq!(
            battery_charge_color(&reading(15, PowerState::NotCharging)),
            ERROR()
        );
        assert_eq!(
            battery_charge_color(&reading(0, PowerState::NotCharging)),
            ERROR()
        );
        assert_eq!(
            battery_charge_color(&reading(10, PowerState::Charging)),
            ERROR()
        );
        assert_eq!(
            battery_charge_color(&BatteryUi::Unavailable("timed out".into())),
            TEXT_MUTED()
        );
    }

    #[test]
    fn battery_tooltip_only_shows_over_the_painted_chip() {
        let chip = Rect::from_min_size(pos2(430.0, 152.0), vec2(61.0, 24.0));
        assert!(pointer_over_chip(Some(chip), Some(chip.center())));
        assert!(pointer_over_chip(Some(chip), Some(pos2(440.0, 164.0))));
        assert!(!pointer_over_chip(Some(chip), Some(pos2(420.0, 164.0))));
        assert!(!pointer_over_chip(Some(chip), Some(pos2(500.0, 164.0))));
        assert!(!pointer_over_chip(None, Some(pos2(440.0, 164.0))));
        assert!(!pointer_over_chip(Some(chip), None));
    }

    #[test]
    fn link_change_drops_previous_link_battery_until_the_new_reading_arrives() {
        let reading = BatteryUi::Reading(BatteryReading {
            percent: 95,
            power: PowerState::NotCharging,
        });
        let mut link = Some(LinkKind::Receiver);
        let mut battery = Some(reading.clone());

        // Same link: keep showing the reading while the refresh runs.
        adopt_link(&mut link, &mut battery, LinkKind::Receiver);
        assert_eq!(link, Some(LinkKind::Receiver));
        assert_eq!(battery, Some(reading));

        // Link changed (e.g. cable plugged in): drop the old link's battery.
        adopt_link(&mut link, &mut battery, LinkKind::Wired);
        assert_eq!(link, Some(LinkKind::Wired));
        assert_eq!(battery, None);
    }

    #[test]
    fn restore_page_defaults_scopes_pages_and_backups_reset_the_whole_mouse() {
        let mut draft = Draft::new(&baseline_snapshot());
        draft.set_preset_dpi(0, 450).unwrap();
        draft.set_polling(PollingRate::Hz1000);
        draft.set_key(3, 0x130300).unwrap();

        let mut presets = draft.clone();
        restore_page_defaults(&mut presets, Page::Presets).unwrap();
        assert_eq!(presets.preset(0).unwrap().dpi, Some(400));
        assert_eq!(
            presets.polling(),
            Some(PollingRate::Hz1000),
            "presets reset must keep performance edits"
        );
        assert_eq!(
            presets.keymap().code(3).unwrap(),
            0x130300,
            "presets reset must keep button edits"
        );

        let mut performance = draft.clone();
        restore_page_defaults(&mut performance, Page::Performance).unwrap();
        assert_eq!(performance.polling(), Some(PollingRate::Hz500));
        assert_eq!(performance.preset(0).unwrap().dpi, Some(450));
        assert_eq!(performance.keymap().code(3).unwrap(), 0x130300);

        let mut buttons = draft.clone();
        restore_page_defaults(&mut buttons, Page::Buttons).unwrap();
        assert_eq!(buttons.keymap().code(3).unwrap(), 0x101000);
        assert_eq!(buttons.preset(0).unwrap().dpi, Some(450));
        assert_eq!(buttons.polling(), Some(PollingRate::Hz1000));

        let mut backups = draft.clone();
        restore_page_defaults(&mut backups, Page::Backups).unwrap();
        assert_eq!(backups.preset(0).unwrap().dpi, Some(400));
        assert_eq!(backups.preset(1).unwrap().dpi, Some(800));
        assert_eq!(backups.preset(4).unwrap().dpi, Some(4000));
        assert_eq!(backups.polling(), Some(PollingRate::Hz500));
        assert_eq!(backups.keymap().code(3).unwrap(), 0x101000);

        // Resets only stage target values; Discard still returns to the last
        // read/written state and clears everything.
        backups.discard();
        assert!(!backups.has_pending());

        // Overview and About are static/read-only: their page reset never stages anything.
        let mut overview = Draft::new(&baseline_snapshot());
        overview.set_preset_dpi(0, 450).unwrap();
        restore_page_defaults(&mut overview, Page::Overview).unwrap();
        assert_eq!(overview.preset(0).unwrap().dpi, Some(450));
        assert_eq!(overview.review().changes.len(), 1);
        let mut about = Draft::new(&baseline_snapshot());
        about.set_preset_dpi(0, 450).unwrap();
        restore_page_defaults(&mut about, Page::About).unwrap();
        assert_eq!(about.preset(0).unwrap().dpi, Some(450));
        assert_eq!(about.review().changes.len(), 1);
    }

    #[test]
    fn about_page_is_a_static_seventh_destination() {
        assert_eq!(
            Page::ALL,
            [
                Page::Overview,
                Page::Presets,
                Page::Performance,
                Page::Buttons,
                Page::Macros,
                Page::Backups,
                Page::About
            ]
        );
        assert_eq!(Page::Macros.nav_label(), "Macros");
        assert_eq!(Page::Macros.title(), "Macros");
        assert_eq!(Page::Macros.subtitle(), "Record, edit and assign mouse macros.");
        assert_eq!(Page::Macros.icon(), Icon::Macro);
        assert_eq!(Page::About.nav_label(), "About");
        assert_eq!(Page::About.title(), "About");
        assert_eq!(Page::About.subtitle(), "Version and credits.");
        assert_eq!(Page::About.icon(), Icon::Info);
        assert_eq!(APP_VERSION, concat!("v", env!("CARGO_PKG_VERSION")));
        assert_eq!(ABOUT_DEVELOPER, "mayzen");
        assert!(!ABOUT_DEVELOPER.contains("maagli"));
        assert!(ABOUT_DESCRIPTION.contains("USB cable"));
        assert!(ABOUT_DESCRIPTION.contains("2.4 GHz receiver"));
        assert!(ABOUT_DESCRIPTION.contains("Apply"));
        assert!(ABOUT_INDEPENDENCE.contains("Independent"));
        assert!(ABOUT_INDEPENDENCE.contains("unofficial"));
        assert!(ABOUT_INDEPENDENCE.contains("Redragon"));
        for page in Page::ALL {
            assert_eq!(is_static_page(page), page == Page::About, "{page:?}");
        }
    }

    #[test]
    fn about_developer_spotlight_helpers_are_consistent() {
        assert_eq!(ABOUT_DEVELOPER_ROLE, "Developer of M725 Control");
        assert_eq!(developer_monogram(ABOUT_DEVELOPER), "M");
        assert_eq!(developer_monogram("  mayzen"), "M");
        assert_eq!(developer_monogram("123"), "1");
        assert_eq!(developer_monogram(""), "?");
        assert_eq!(about_layout(656.0), (408.0, 232.0));
        let (app_w, dev_w) = about_layout(820.0);
        assert!((dev_w - 278.8).abs() < 0.01, "{dev_w}");
        assert!((app_w + dev_w + SPACE_4 - 820.0).abs() < 0.01);
        assert_eq!(about_layout(1200.0), (884.0, 300.0));
    }

    #[test]
    fn mayzen_portrait_asset_is_embedded_circular_png() {
        let image = mayzen_portrait_image().expect("embedded portrait should decode");
        let size = image.resolution();
        assert_eq!(size, [MAYZEN_PORTRAIT_SIZE, MAYZEN_PORTRAIT_SIZE]);
        let [w, h] = size;
        let pixels = image.pixels();
        assert_eq!(pixels.first().map(|p| p.a()), Some(0));
        assert_eq!(pixels.last().map(|p| p.a()), Some(0));
        let center = pixels[(h / 2) * w + w / 2];
        assert_eq!(center.a(), 255);
        let sum = u32::from(center.r()) + u32::from(center.g()) + u32::from(center.b());
        assert!(sum > 0, "centre pixel should carry photo colour");
    }

    #[test]
    fn page_defaults_only_apply_to_editing_pages() {
        assert_eq!(
            Page::ALL.map(has_page_defaults),
            [false, true, true, true, false, true, false]
        );
        assert!(!has_page_defaults(Page::Macros));
    }

    #[test]
    fn page_defaults_hover_explains_pending_behaviour_for_every_editing_page() {
        for page in Page::ALL.into_iter().filter(|page| has_page_defaults(*page)) {
            let text = page_defaults_hover(page);
            assert!(
                text.contains("pending changes") && text.contains("Nothing is written until Apply"),
                "{page:?}: {text}"
            );
        }
        assert!(page_defaults_hover(Page::Overview).contains("Restore app defaults"));
        assert!(page_defaults_hover(Page::Presets).contains("4,000"));
        assert!(page_defaults_hover(Page::Performance).contains("500 Hz"));
        assert!(page_defaults_hover(Page::Buttons).contains("original button map"));
        assert!(page_defaults_hover(Page::Backups).contains("DPI presets, Performance and Buttons"));
        assert!(page_defaults_hover(Page::Macros).contains("stored locally"));
        assert!(!page_defaults_hover(Page::Macros).contains("pending changes"));
        assert!(page_defaults_hover(Page::About).contains("About"));
    }

    #[test]
    fn pending_counts_start_at_zero() {
        let draft = Draft::new(&baseline_snapshot());
        assert_eq!(pending_counts(&draft), [0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn pending_counts_attribute_preset_edits_to_presets() {
        let mut draft = Draft::new(&baseline_snapshot());
        draft.set_preset_dpi(0, 450).unwrap();
        draft.set_active_preset(3).unwrap();
        draft.set_preset_enabled(3, false).unwrap();
        assert_eq!(pending_counts(&draft), [0, 3, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn pending_counts_put_polling_on_performance() {
        let mut draft = Draft::new(&baseline_snapshot());
        draft.set_polling(PollingRate::Hz1000);
        assert_eq!(pending_counts(&draft), [0, 0, 1, 0, 0, 0, 0]);
    }

    #[test]
    fn pending_counts_split_settings_and_buttons() {
        let mut draft = Draft::new(&baseline_snapshot());
        draft.set_polling(PollingRate::Hz1000);
        draft.set_preset_dpi(0, 450).unwrap();
        draft.set_preset_rgb(2, [255, 60, 0]).unwrap();
        draft.set_key(3, 0x130300).unwrap();
        draft.set_key(5, 0x100200).unwrap();
        assert_eq!(pending_counts(&draft), [0, 2, 1, 2, 0, 0, 0]);
    }

    #[test]
    fn overview_data_reads_baseline_stage_polling_buttons_and_lists() {
        let draft = Draft::new(&baseline_snapshot());
        let data = overview_data(&draft, &[], &[], &[]);
        assert_eq!(data.active_stage, 2);
        assert_eq!(data.active_dpi, Some(1600));
        assert_eq!(data.active_rgb, Some([0, 255, 0]));
        assert_eq!(overview_active_value(&data), "1,600 DPI");
        assert_eq!(overview_active_caption(&data), "Dpi3 · #00FF00");
        assert_eq!(overview_polling_value(&data), "500 Hz");
        assert_eq!(overview_polling_caption(&data), "8 ms debounce");
        let names: Vec<&str> = data.callouts.iter().map(|callout| callout.name).collect();
        assert_eq!(names, vec!["Left", "Middle", "Right", "Forward", "Back", "DPI"]);
        assert_eq!(
            data.callouts[0].action,
            code_display_or_unknown(draft.keymap().code(0).unwrap())
        );
        assert_eq!(
            data.callouts[5].action,
            code_display_or_unknown(draft.keymap().code(5).unwrap())
        );
        assert_eq!(data.assigned_primary, BUTTON_RECORD_COUNT);
        assert_eq!(data.backup_count, 0);
        assert_eq!(data.profile_count, 0);
    }

    #[test]
    fn buttons_page_lists_six_buttons_skips_6_and_7_and_keeps_preserved_codes() {
        let mut draft = Draft::new(&baseline_snapshot());
        let baseline = button_records(draft.keymap(), draft.previous_keymap());
        assert_eq!(baseline, vec![0, 1, 2, 3, 4, 5]);

        draft
            .set_action(9, KeyAction::Fixed(FixedAction::Copy))
            .unwrap();
        draft
            .set_action(12, KeyAction::Fixed(FixedAction::Paste))
            .unwrap();
        draft
            .set_action(3, KeyAction::Fixed(FixedAction::DpiCycle))
            .unwrap();
        assert_eq!(
            button_records(draft.keymap(), draft.previous_keymap()),
            vec![0, 1, 2, 3, 4, 5, 9, 12]
        );

        // Hidden records 6 and 7 keep their undisclosed factory codes in the
        // wire block even though the UI neither lists nor edits them.
        assert_eq!(draft.keymap().code(6).unwrap(), 0xA0_3000);
        assert_eq!(draft.keymap().code(7).unwrap(), 0xA0_3100);
        draft.restore_button_defaults().unwrap();
        assert_eq!(draft.keymap().code(6).unwrap(), 0xA0_3000);
        assert_eq!(draft.keymap().code(7).unwrap(), 0xA0_3100);
    }

    #[test]
    fn overview_data_tracks_pending_edits_and_readable_saved_entries() {
        let mut draft = Draft::new(&baseline_snapshot());
        draft.set_preset_dpi(0, 450).unwrap();
        draft.set_active_preset(0).unwrap();
        draft.set_preset_rgb(0, [255, 60, 0]).unwrap();
        draft.set_polling(PollingRate::Hz1000);
        draft.set_debounce(Debounce::Ms12);
        draft
            .set_action(0, KeyAction::Fixed(FixedAction::RightClick))
            .unwrap();
        draft.set_action(1, KeyAction::Fixed(FixedAction::LeftClick)).unwrap();

        let backup = |readable: bool| BackupEntry {
            path: PathBuf::from("unused"),
            file_name: "unused.txt".into(),
            stamp_key: None,
            size_bytes: 0,
            readable,
            summary: String::new(),
        };
        let profile = |readable: bool| ProfileEntry {
            path: PathBuf::from("unused"),
            name: "Unused".into(),
            stamp_key: None,
            size_bytes: 0,
            readable,
            summary: String::new(),
        };
        let backups = [backup(true), backup(true), backup(false)];
        let profiles = [profile(true), profile(false)];
        let data = overview_data(&draft, &[], &backups, &profiles);

        assert_eq!(data.active_stage, 0);
        assert_eq!(data.active_dpi, Some(450));
        assert_eq!(data.active_rgb, Some([255, 60, 0]));
        assert_eq!(overview_active_value(&data), "450 DPI");
        assert_eq!(overview_active_caption(&data), "Dpi1 · #FF3C00");
        assert_eq!(overview_polling_value(&data), "1,000 Hz");
        assert_eq!(overview_polling_caption(&data), "12 ms debounce");
        assert_eq!(
            data.callouts[0].action,
            code_display_or_unknown(draft.keymap().code(0).unwrap())
        );
        assert_eq!(data.assigned_primary, BUTTON_RECORD_COUNT);
        assert_eq!(data.backup_count, 2);
        assert_eq!(data.profile_count, 1);
    }

    #[test]
    fn overview_data_resolves_macro_names_and_missing_library_entries() {
        let mut draft = Draft::new(&baseline_snapshot());
        draft
            .set_macro_assignment(3, 0, MacroRelease::ReleaseStop)
            .unwrap();
        draft
            .set_macro_assignment(4, 1, MacroRelease::Repeat(3))
            .unwrap();
        let events = vec![MacroEvent::key(10, 0x04, true)];
        let library = vec![test_macro("macro_1", events.clone())];

        let data = overview_data(&draft, &library, &[], &[]);
        assert_eq!(data.callouts[3].name, "Forward");
        assert_eq!(data.callouts[3].action, "Macro macro_1 · Release Stop");
        assert_eq!(data.callouts[4].name, "Back");
        assert_eq!(
            data.callouts[4].action,
            "Macro #1 3 times (not in library)"
        );

        // Without the library the references stay visibly unresolved rather
        // than turning into hex codes, and non-macro rows are unchanged.
        let unresolved = overview_data(&draft, &[], &[], &[]);
        assert_eq!(
            unresolved.callouts[3].action,
            "Macro #0 Release Stop (not in library)"
        );
        assert_eq!(
            unresolved.callouts[0].action,
            code_display_or_unknown(draft.keymap().code(0).unwrap())
        );
    }

    #[test]
    fn compact_apply_feedback_has_no_extra_copy_and_keeps_full_detail() {
        let base = ApplyReport {
            settings_applied: true,
            keymap_applied: true,
            settings_verdict: None,
            keymap_verdict: Some(KeymapReadbackVerdict::Exact),
            snapshot: None,
            warnings: Vec::new(),
            macro_uploaded: None,
        };
        let (kind, detail) = compact_apply_feedback(&base);
        assert_eq!(kind, CalloutKind::Success);
        assert_eq!(detail.len(), 2);

        let mut stale = base.clone();
        stale.keymap_verdict = Some(KeymapReadbackVerdict::StaleEqualsPrevious);
        stale.warnings.push(
            "Button map written and echoed by the mouse, but its read-back still shows the previous block (known firmware quirk). Read-back cannot confirm the new mapping - verify by pressing the button.".into(),
        );
        let (kind, detail) = compact_apply_feedback(&stale);
        assert_eq!(kind, CalloutKind::Warning);
        assert!(detail.iter().any(|note| note.contains("previous block")));

        let mut template_only = base.clone();
        template_only.keymap_applied = false;
        template_only.warnings.push(
            "Settings read back as written. The four write-template bytes read back as 0x00, as expected.".into(),
        );
        let (kind, detail) = compact_apply_feedback(&template_only);
        assert_eq!(kind, CalloutKind::Success);
        assert!(detail.iter().any(|note| note.contains("write-template")));

        let mut macro_upload = base.clone();
        macro_upload.macro_uploaded = Some(145);
        let (kind, detail) = compact_apply_feedback(&macro_upload);
        assert_eq!(kind, CalloutKind::Success);
        assert!(detail.iter().any(|note| note == "Macro list uploaded (145 bytes)."));
    }

    #[test]
    fn only_write_template_notes_keep_the_success_accent() {
        assert!(apply_warning_is_benign(
            "Settings read back as written. The four write-template bytes read back as 0x00, as expected."
        ));
        assert!(!apply_warning_is_benign(
            "Button map written and echoed by the mouse, but its read-back still shows the previous block."
        ));
        assert!(!apply_warning_is_benign(
            "Changes were written, but refreshing the device view failed (timeout). Click Read from mouse to reload."
        ));
    }

    #[test]
    fn scenario_names_parse_and_reject_unknown() {
        assert_eq!(Scenario::parse("overview"), Some(Scenario::Overview));
        assert_eq!(Scenario::parse("presets"), Some(Scenario::Presets));
        assert_eq!(Scenario::parse("presets-dirty"), Some(Scenario::PresetsDirty));
        assert_eq!(
            Scenario::parse("presets-extended"),
            Some(Scenario::PresetsExtended)
        );
        assert_eq!(
            Scenario::parse("experimental"),
            Some(Scenario::PresetsExtended),
            "legacy alias kept for older capture scripts"
        );
        assert_eq!(Scenario::parse("performance"), Some(Scenario::Performance));
        assert_eq!(
            Scenario::parse("performance-dirty"),
            Some(Scenario::PerformanceDirty)
        );
        assert_eq!(Scenario::parse("buttons"), Some(Scenario::Buttons));
        assert_eq!(
            Scenario::parse("buttons-extended"),
            Some(Scenario::ButtonsExtended)
        );
        assert_eq!(Scenario::parse("backups"), Some(Scenario::Backups));
        assert_eq!(Scenario::parse("about"), Some(Scenario::About));
        assert_eq!(Scenario::parse("toast"), Some(Scenario::Toast));
        assert_eq!(Scenario::parse("toast-success"), Some(Scenario::ToastSuccess));
        assert_eq!(Scenario::parse("confirm-read"), Some(Scenario::ConfirmRead));
        assert_eq!(
            Scenario::parse("confirm-restore"),
            Some(Scenario::ConfirmRestore)
        );
        assert_eq!(Scenario::parse("profile-save"), Some(Scenario::ProfileSave));
        assert_eq!(
            Scenario::parse("rename-profile"),
            Some(Scenario::RenameProfile)
        );
        assert_eq!(Scenario::parse("copy-profile"), Some(Scenario::CopyProfile));
        assert_eq!(
            Scenario::parse("confirm-reset-profile"),
            Some(Scenario::ConfirmResetProfile)
        );
        assert_eq!(
            Scenario::parse("export-profile"),
            Some(Scenario::ExportProfile)
        );
        assert_eq!(
            Scenario::parse("import-profile"),
            Some(Scenario::ImportProfile)
        );
        assert_eq!(
            Scenario::parse("confirm-delete-profile"),
            Some(Scenario::ConfirmDeleteProfile)
        );
        assert_eq!(
            Scenario::parse("confirm-delete-backup"),
            Some(Scenario::ConfirmDeleteBackup)
        );
        assert_eq!(
            Scenario::parse("overview-macro"),
            Some(Scenario::OverviewMacro)
        );
        assert_eq!(Scenario::parse("macros"), Some(Scenario::Macros));
        assert_eq!(Scenario::parse("macros-empty"), Some(Scenario::MacrosEmpty));
        assert_eq!(
            Scenario::parse("macros-editor"),
            Some(Scenario::MacrosEditor)
        );
        assert_eq!(
            Scenario::parse("macros-buttons"),
            Some(Scenario::MacrosButtons)
        );
        assert_eq!(
            Scenario::parse("macros-recorder"),
            Some(Scenario::MacrosRecorder)
        );
        assert_eq!(Scenario::parse("error"), Some(Scenario::Error));
        // The review dialog no longer exists.
        assert_eq!(Scenario::parse("review"), None);
        assert_eq!(Scenario::parse("review-restore"), None);
        assert_eq!(Scenario::parse("nope"), None);
    }

    #[test]
    fn profile_save_requires_snapshot_no_busy_and_no_pending_edits() {
        assert!(can_save_profile(true, false, false));
        assert!(!can_save_profile(false, false, false));
        assert!(!can_save_profile(true, true, false));
        assert!(!can_save_profile(true, false, true));
    }

    #[test]
    fn profile_restore_label_quotes_name() {
        assert_eq!(profile_restore_label("Gaming"), "Profile \"Gaming\"");
    }

    #[test]
    fn copy_name_suggestion_appends_copy_within_the_name_limit() {
        assert_eq!(copy_name_suggestion("Gaming"), "Gaming copy");
        assert_eq!(copy_name_suggestion("  Work  "), "Work copy");
        let long = "x".repeat(profile_store::PROFILE_MAX_NAME_CHARS);
        let suggested = copy_name_suggestion(&long);
        assert!(suggested.ends_with(" copy"));
        assert_eq!(
            suggested.chars().count(),
            profile_store::PROFILE_MAX_NAME_CHARS
        );
        let full = format!("{} copy", "y".repeat(35));
        assert_eq!(copy_name_suggestion(&full), full);
        assert!(profile_store::validate_profile_name(&suggested).is_ok());
        assert_eq!(copy_name_suggestion("   "), "Profile copy");
    }

    #[test]
    fn performance_sleep_labels_are_plain_for_every_option_and_preserved_values() {
        // Every listed option, captured or not, uses plain minutes.
        for (field, minutes) in [
            (SleepField::BtLevel1, 1u8),
            (SleepField::BtLevel1, 15),
            (SleepField::BtLevel2, 3),
            (SleepField::BtLevel2, 30),
            (SleepField::G24Level1, 10),
            (SleepField::G24Level1, 15),
            (SleepField::G24Level2, 3),
            (SleepField::G24Level2, 30),
        ] {
            assert_eq!(
                sleep_selected_text(field, minutes),
                format!("{minutes} min")
            );
        }

        // Raw 7 was never in any field's option list: preserved, never offered.
        for field in SleepField::ALL {
            assert_eq!(
                sleep_selected_text(field, 7),
                "Unlisted value 7 min (preserved)"
            );
        }

        // Menu option labels are plain minutes regardless of evidence level.
        for option in [
            SleepOption {
                minutes: 10,
                confirmed: true,
            },
            SleepOption {
                minutes: 1,
                confirmed: false,
            },
        ] {
            assert_eq!(sleep_option_text(option), format!("{} min", option.minutes));
        }
        for field in SleepField::ALL {
            for option in sleep_options(field) {
                assert_eq!(sleep_option_text(*option), format!("{} min", option.minutes));
            }
        }
    }

    #[test]
    fn performance_polling_titles_use_thousands_separator() {
        assert_eq!(polling_title(PollingRate::Hz125), "125 Hz");
        assert_eq!(polling_title(PollingRate::Hz250), "250 Hz");
        assert_eq!(polling_title(PollingRate::Hz500), "500 Hz");
        assert_eq!(polling_title(PollingRate::Hz1000), "1,000 Hz");
        for rate in [
            PollingRate::Hz125,
            PollingRate::Hz250,
            PollingRate::Hz500,
            PollingRate::Hz1000,
        ] {
            assert_eq!(
                polling_title(rate),
                format!("{} Hz", model::format_thousands(rate.hz() as u32))
            );
        }
    }

    #[test]
    fn pending_counts_attribute_debounce_and_sleep_edits_to_performance() {
        let mut draft = Draft::new(&baseline_snapshot());
        draft.set_debounce(Debounce::Ms12);
        draft.set_sleep_minutes(SleepField::BtLevel1, 5).unwrap();
        draft.set_sleep_minutes(SleepField::G24Level1, 15).unwrap();
        draft.set_sleep_minutes(SleepField::G24Level2, 30).unwrap();

        let review = draft.review();
        assert!(review
            .changes
            .iter()
            .any(|change| change.area == ChangeArea::Settings && change.text.starts_with("Debounce:")));
        for field in [
            SleepField::BtLevel1,
            SleepField::G24Level1,
            SleepField::G24Level2,
        ] {
            let prefix = format!("Sleep {}:", field.label());
            assert!(review
                .changes
                .iter()
                .any(|change| change.area == ChangeArea::Settings && change.text.starts_with(&prefix)));
        }
        let settings_total = review
            .changes
            .iter()
            .filter(|change| change.area == ChangeArea::Settings)
            .count();
        let buttons_total = review
            .changes
            .iter()
            .filter(|change| change.area == ChangeArea::Buttons)
            .count();
        assert_eq!(settings_total, 4);
        assert_eq!(buttons_total, 0);

        let counts = pending_counts(&draft);
        assert_eq!(counts, [0, 0, settings_total, 0, 0, 0, 0]);
        assert_eq!(counts, [0, 0, 4, 0, 0, 0, 0]);
        assert_eq!(counts[3], buttons_total);
    }

    #[test]
    fn button_action_menu_groups_and_labels_cover_all_categories() {
        let keyboard = |modifiers: KeyboardModifiers, name: &str| KeyAction::Keyboard {
            modifiers,
            key: keyboard_key_by_name(name).expect("curated keyboard key"),
        };
        let none = KeyboardModifiers::from_bits(0).expect("zero modifier bits");

        let groups = action_groups();
        let titles: Vec<&str> = groups.iter().map(|(title, _)| *title).collect();
        assert_eq!(
            titles,
            vec![
                "Mouse & DPI",
                "Fire keys",
                "Keyboard",
                "Multimedia",
                "System Function",
                "Office Key",
                "Macro",
            ]
        );
        assert_eq!(groups.len(), 7);
        assert!(groups[6].1.is_empty());

        let action =
            |fixed: FixedAction| ActionChoice::Action(KeyAction::Fixed(fixed));
        assert_eq!(
            groups[0].1,
            vec![
                action(FixedAction::LeftClick),
                action(FixedAction::MiddleClick),
                action(FixedAction::RightClick),
                action(FixedAction::Back),
                action(FixedAction::Forward),
                action(FixedAction::DpiPlus),
                action(FixedAction::DpiMinus),
                action(FixedAction::DpiCycle),
            ]
        );
        assert_eq!(groups[1].1, vec![ActionChoice::Fire]);
        assert_eq!(groups[2].1, vec![ActionChoice::Keyboard]);
        assert_eq!(
            groups[3].1,
            vec![
                action(FixedAction::OpenPlayer),
                action(FixedAction::PlayPause),
                action(FixedAction::Stop),
                action(FixedAction::PreTrack),
                action(FixedAction::NextTrack),
                action(FixedAction::VolumeMinus),
                action(FixedAction::VolumePlus),
                action(FixedAction::Mute),
                action(FixedAction::WwwHome),
                action(FixedAction::WwwRefresh),
                action(FixedAction::WwwStop),
                action(FixedAction::WwwBack),
                action(FixedAction::WwwForward),
                action(FixedAction::WwwFavorites),
                action(FixedAction::WwwSearch),
                action(FixedAction::MyComputer),
                action(FixedAction::Calculator),
                action(FixedAction::Email),
            ]
        );
        assert_eq!(
            groups[4].1,
            vec![
                action(FixedAction::Sleep),
                action(FixedAction::WakeUp),
                action(FixedAction::Power),
            ]
        );
        assert_eq!(
            groups[5].1,
            vec![
                action(FixedAction::Open),
                action(FixedAction::New),
                action(FixedAction::Undo),
                action(FixedAction::Save),
                action(FixedAction::Copy),
                action(FixedAction::Cut),
                action(FixedAction::Paste),
                action(FixedAction::Find),
                action(FixedAction::SelectAll),
                action(FixedAction::ZoomOut),
                action(FixedAction::ZoomIn),
            ]
        );

        // Every fixed action is offered exactly once across the menu, plus the
        // single Fire entry and the single Keyboard entry (42 choices) when the
        // macro library is empty. The Macro group is still present (empty) so
        // the chooser can show its "No stored macros" hint.
        let offered: Vec<ActionChoice> = groups
            .iter()
            .flat_map(|(_, choices)| choices.iter().copied())
            .collect();
        assert_eq!(offered.len(), FixedAction::ALL.len() + 2);
        assert_eq!(offered.len(), 42);
        for fixed in FixedAction::ALL {
            let choice = action(*fixed);
            assert_eq!(
                offered.iter().filter(|candidate| **candidate == choice).count(),
                1,
                "{fixed:?} should appear exactly once"
            );
        }
        for choice in offered.iter() {
            assert_eq!(
                offered.iter().filter(|candidate| *candidate == choice).count(),
                1,
                "{choice:?} should appear exactly once"
            );
        }

        // The single Fire and Keyboard entries cover every timing/key variant
        // and keep the row's existing details when re-picked.
        let fire = ActionChoice::Fire;
        let keyboard_choice = ActionChoice::Keyboard;
        let fire_25_4 = KeyAction::Fire { interval_ms: 25, count: 4 };
        let keyboard_z = keyboard(KeyboardModifiers::CTRL.union(KeyboardModifiers::SHIFT), "z");
        assert!(fire.is_selected(Some(fire_25_4)));
        assert!(!fire.is_selected(Some(keyboard_z)));
        assert!(keyboard_choice.is_selected(Some(keyboard_z)));
        assert!(!keyboard_choice.is_selected(Some(fire_25_4)));
        assert_eq!(fire.resolve(Some(fire_25_4)), fire_25_4);
        assert_eq!(keyboard_choice.resolve(Some(keyboard_z)), keyboard_z);
        assert_eq!(fire.resolve(None), KeyAction::Fire { interval_ms: 50, count: 2 });
        assert_eq!(
            fire.resolve(Some(keyboard_z)),
            KeyAction::Fire { interval_ms: 50, count: 2 }
        );
        assert_eq!(keyboard_choice.resolve(None), keyboard(none, "a"));
        assert_eq!(keyboard_choice.resolve(Some(fire_25_4)), keyboard(none, "a"));
        assert_eq!(fire.label(), "Fire");
        assert_eq!(keyboard_choice.label(), "Keyboard");
        assert_eq!(action(FixedAction::ZoomIn).label(), "Zoom In");

        // Chooser labels are the plain protocol display text: no evidence
        // suffixes, no experimental markers.
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::LeftClick)), "Left click");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::Forward)), "Forward");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::DpiCycle)), "DPI Cycle");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::PlayPause)), "Play/Pause");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::VolumePlus)), "Volume +");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::Sleep)), "Sleep");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::WakeUp)), "Wake Up");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::Power)), "Power");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::Open)), "Open");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::New)), "New");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::Undo)), "Undo");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::Save)), "Save");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::Copy)), "Copy");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::Cut)), "Cut");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::Paste)), "Paste");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::Find)), "Find");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::SelectAll)), "Select All");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::ZoomOut)), "Zoom Out");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::ZoomIn)), "Zoom In");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::RightClick)), "Right click");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::MiddleClick)), "Middle click");
        assert_eq!(action_display(KeyAction::Fixed(FixedAction::Back)), "Back");
        assert_eq!(
            action_display(KeyAction::Fire { interval_ms: 50, count: 2 }),
            "Fire 50 ms / 2 keys"
        );
        assert_eq!(
            action_display(KeyAction::Fire { interval_ms: 10, count: 3 }),
            "Fire 10 ms / 3 keys"
        );
        assert_eq!(
            action_display(KeyAction::Fire { interval_ms: 25, count: 4 }),
            "Fire 25 ms / 4 keys"
        );
        assert_eq!(action_display(keyboard(none, "a")), "Keyboard A");
        assert_eq!(
            action_display(keyboard(KeyboardModifiers::CTRL, "b")),
            "Keyboard Ctrl + B"
        );
        assert_eq!(
            action_display(keyboard(KeyboardModifiers::SHIFT, "b")),
            "Keyboard Shift + B"
        );
        assert_eq!(
            action_display(keyboard(KeyboardModifiers::ALT, "b")),
            "Keyboard Alt + B"
        );
        assert_eq!(
            action_display(keyboard(KeyboardModifiers::CTRL.union(KeyboardModifiers::SHIFT), "z")),
            "Keyboard Ctrl + Shift + Z"
        );
        assert_eq!(
            action_display(keyboard(KeyboardModifiers::WIN, "a")),
            "Keyboard Win + A"
        );
    }

    #[test]
    fn every_offered_action_and_extended_setting_applies_without_opt_in() {
        let keyboard = |modifiers: KeyboardModifiers, name: &str| KeyAction::Keyboard {
            modifiers,
            key: keyboard_key_by_name(name).expect("curated keyboard key"),
        };
        let none = KeyboardModifiers::from_bits(0).expect("zero modifier bits");

        // Every action the chooser offers can be written to a fresh draft
        // (42 choices: 40 fixed actions, the single Fire entry defaulting to
        // 50 ms / 2 keys, and the single Keyboard entry defaulting to A). The
        // empty Macro group has no entries to resolve.
        let offered: Vec<KeyAction> = action_groups()
            .iter()
            .flat_map(|(_, choices)| choices.iter())
            .filter(|choice| !matches!(choice, ActionChoice::Macro(_)))
            .map(|choice| choice.resolve(None))
            .collect();
        assert_eq!(offered.len(), FixedAction::ALL.len() + 2);
        assert_eq!(offered.len(), 42);
        for action in offered {
            let mut draft = Draft::new(&baseline_snapshot());
            draft
                .set_action(3, action)
                .unwrap_or_else(|e| panic!("{action:?} must be allowed: {e}"));
            assert_eq!(
                draft.keymap().code(3).unwrap(),
                encode_key_action(action).unwrap(),
                "{action:?}"
            );
        }

        // Extended keyboard and Fire choices, live-tested mouse keys and the
        // full DPI range, RGB colours and uncaptured sleep options all apply
        // on a fresh draft with no toggle.
        let extended = [
            KeyAction::Fixed(FixedAction::RightClick),
            KeyAction::Fixed(FixedAction::Back),
            KeyAction::Fire { interval_ms: 25, count: 4 },
            KeyAction::Fire { interval_ms: 100, count: 5 },
            keyboard(none, "q"),
            keyboard(KeyboardModifiers::CTRL.union(KeyboardModifiers::SHIFT), "z"),
            keyboard(KeyboardModifiers::WIN, "a"),
        ];
        for action in extended {
            let mut draft = Draft::new(&baseline_snapshot());
            draft
                .set_action(3, action)
                .unwrap_or_else(|e| panic!("{action:?} must be allowed: {e}"));
            let review = draft.review();
            assert_eq!(review.changes.len(), 1, "{action:?}");
            let text = &review.changes[0].text;
            assert!(!text.contains("experimental"), "{text}");
            assert!(!text.contains("live-tested"), "{text}");
            assert!(text.ends_with(&action_display(action)), "{text}");
            assert!(
                review
                    .warnings
                    .iter()
                    .all(|w| !w.to_lowercase().contains("experimental")),
                "{:?}",
                review.warnings
            );
        }

        let mut draft = Draft::new(&baseline_snapshot());
        for dpi in [50, 350, 4100, 10000] {
            draft.set_preset_dpi(0, dpi).unwrap();
            assert_eq!(draft.preset(0).unwrap().dpi, Some(dpi));
        }
        assert!(draft.set_preset_dpi(0, 425).is_err());
        assert!(draft.set_preset_dpi(0, 10050).is_err());
        assert!(draft.set_preset_dpi(0, 12800).is_err());
        assert_eq!(draft.preset(0).unwrap().dpi, Some(10000));
        draft.set_preset_rgb(2, [255, 0, 0]).unwrap();
        draft.set_sleep_minutes(SleepField::G24Level1, 15).unwrap();
        draft.set_sleep_minutes(SleepField::G24Level2, 30).unwrap();
        draft.set_sleep_minutes(SleepField::BtLevel1, 1).unwrap();
        let review = draft.review();
        assert!(
            review
                .changes
                .iter()
                .all(|c| !c.text.contains("experimental") && !c.text.contains("live-tested")),
            "{:?}",
            review.changes
        );
        assert!(
            review
                .warnings
                .iter()
                .all(|w| !w.to_lowercase().contains("experimental")),
            "{:?}",
            review.warnings
        );

        // Unknown and macro codes remain rejected/preserved.
        assert!(draft.set_key(3, 0x123456).is_err());
        assert!(draft.set_key(3, 0xA03000).is_err());
    }

    #[test]
    fn button_row_selected_labels_are_plain() {
        use m725_protocol::encode_key_action;

        let keyboard_code = |modifiers: KeyboardModifiers, name: &str| {
            let key = keyboard_key_by_name(name).expect("curated keyboard key");
            encode_key_action(KeyAction::Keyboard { modifiers, key }).expect("curated keyboard code")
        };
        let none = KeyboardModifiers::from_bits(0).expect("zero modifier bits");

        assert_eq!(action_selected_label(0), "Unassigned");
        assert_eq!(action_selected_label(FixedAction::LeftClick.code()), "Left click");
        assert_eq!(action_selected_label(FixedAction::Forward.code()), "Forward");
        assert_eq!(action_selected_label(FixedAction::RightClick.code()), "Right click");
        assert_eq!(action_selected_label(FixedAction::MiddleClick.code()), "Middle click");
        assert_eq!(action_selected_label(FixedAction::Back.code()), "Back");
        assert_eq!(
            action_selected_label(encode_key_action(KeyAction::Fire { interval_ms: 50, count: 2 }).unwrap()),
            "Fire 50 ms / 2 keys"
        );
        assert_eq!(
            action_selected_label(encode_key_action(KeyAction::Fire { interval_ms: 10, count: 3 }).unwrap()),
            "Fire 10 ms / 3 keys"
        );
        assert_eq!(
            action_selected_label(encode_key_action(KeyAction::Fire { interval_ms: 25, count: 4 }).unwrap()),
            "Fire 25 ms / 4 keys"
        );
        assert_eq!(action_selected_label(keyboard_code(none, "a")), "Keyboard A");
        assert_eq!(
            action_selected_label(keyboard_code(KeyboardModifiers::CTRL, "b")),
            "Keyboard Ctrl + B"
        );
        assert_eq!(
            action_selected_label(keyboard_code(KeyboardModifiers::CTRL.union(KeyboardModifiers::SHIFT), "z")),
            "Keyboard Ctrl + Shift + Z"
        );
        assert_eq!(
            action_selected_label(keyboard_code(KeyboardModifiers::WIN, "a")),
            "Keyboard Win + A"
        );

        // Unknown factory codes and macro references never reach the selected
        // text (they stay on the read-only Preserved path); the helper does
        // not invent a friendly label for them.
        assert_eq!(action_selected_label(0x00A030), "Unknown");
        assert_eq!(action_selected_label(0x700000), "Unknown");
        assert_eq!(decode_key_action(0x700000), None);
    }

    #[test]
    fn keyboard_key_groups_partition_the_curated_table() {
        let groups = keyboard_key_groups();
        let titles: Vec<&str> = groups.iter().map(|(title, _)| *title).collect();
        assert_eq!(
            titles,
            vec![
                "Letters A-Z",
                "Digits 0-9",
                "Editing & symbols",
                "Function & navigation",
                "Number pad",
                "International & extra",
            ]
        );
        let counts: Vec<usize> = groups.iter().map(|(_, keys)| keys.len()).collect();
        assert_eq!(counts, vec![26, 10, 18, 26, 16, 10]);
        assert_eq!(groups[4].1.first().map(|key| key.label), Some("Num /"));
        assert_eq!(groups[4].1.last().map(|key| key.label), Some("Decimal"));
        assert_eq!(groups[5].1.first().map(|key| key.label), Some("Non-US Backslash"));
        assert_eq!(groups[5].1.last().map(|key| key.label), Some("LANG 2"));
        let listed: Vec<KeyboardKey> = groups
            .iter()
            .flat_map(|(_, keys)| keys.iter().copied())
            .collect();
        assert_eq!(listed, KEYBOARD_KEYS.to_vec());
        assert_eq!(groups[0].1.first().map(|key| key.label), Some("A"));
        assert_eq!(groups[0].1.last().map(|key| key.label), Some("Z"));
        assert_eq!(groups[1].1.first().map(|key| key.label), Some("0"));
        assert_eq!(groups[1].1.last().map(|key| key.label), Some("9"));
    }

    #[test]
    fn pending_counts_with_library_marks_macro_upload_only_with_refs() {
        let m1 = test_macro(
            "macro_1",
            vec![
                MacroEvent::key(10, 0x04, true),
                MacroEvent::key(0, 0x04, false),
            ],
        );
        let m2 = test_macro("macro_2", vec![MacroEvent::key(5, 0x05, true)]);
        let applied = vec![m1.clone()];
        let library = vec![m1, m2];
        let mut draft = Draft::new(&baseline_snapshot());

        // Library edits with no macro references in the key map are local only.
        assert_eq!(
            pending_counts_with_library(&draft, &library, &applied),
            [0, 0, 0, 0, 0, 0, 0]
        );

        draft
            .set_macro_assignment(3, 0, MacroRelease::Regular)
            .unwrap();
        // One button change and one pending macro-list upload on the Macros page.
        assert_eq!(
            pending_counts_with_library(&draft, &library, &applied),
            [0, 0, 0, 1, 1, 0, 0]
        );

        // When the library matches what was last uploaded, only the button
        // change is pending.
        assert_eq!(
            pending_counts_with_library(&draft, &applied, &applied),
            [0, 0, 0, 1, 0, 0, 0]
        );

        // A pure rename does not change the wire payload, so the upload is
        // not pending; the reference still resolves to the new name.
        let mut renamed = applied.clone();
        renamed[0].name = "renamed".into();
        assert_eq!(
            pending_counts_with_library(&draft, &renamed, &applied),
            [0, 0, 0, 1, 0, 0, 0]
        );
    }

    #[test]
    fn action_groups_with_library_appends_macro_entries() {
        let library = vec![
            test_macro("macro_1", vec![MacroEvent::key(0, 0x04, true)]),
            test_macro("macro_2", vec![MacroEvent::key(0, 0x05, true)]),
        ];
        let empty = action_groups_with_library(&[]);
        assert_eq!(empty.len(), 7);
        assert_eq!(empty[6].0, "Macro");
        assert!(empty[6].1.is_empty());

        let groups = action_groups_with_library(&library);
        assert_eq!(groups.len(), 7);
        assert_eq!(
            groups.iter().map(|(title, _)| *title).collect::<Vec<_>>(),
            vec![
                "Mouse & DPI",
                "Fire keys",
                "Keyboard",
                "Multimedia",
                "System Function",
                "Office Key",
                "Macro",
            ]
        );
        assert_eq!(
            groups[6].1,
            vec![ActionChoice::Macro(0), ActionChoice::Macro(1)]
        );
        assert_eq!(
            ActionChoice::Macro(0).label_with_library(&library),
            "macro_1"
        );
        assert_eq!(
            ActionChoice::Macro(1).label_with_library(&library),
            "macro_2"
        );
        assert_eq!(ActionChoice::Macro(2).label_with_library(&library), "Macro #3");

        let reference =
            encode_macro_ref(MacroRef { index: 1, release: MacroRelease::ReleaseStop }).unwrap();
        assert!(ActionChoice::Macro(1).is_selected_for_code(reference, &library));
        assert!(!ActionChoice::Macro(0).is_selected_for_code(reference, &library));
        assert!(!ActionChoice::Fire.is_selected_for_code(reference, &library));
        assert!(ActionChoice::Macro(1).is_selected_for_code(reference, &[]));

        let plain = encode_key_action(KeyAction::Fixed(FixedAction::Forward)).unwrap();
        assert!(ActionChoice::Action(KeyAction::Fixed(FixedAction::Forward))
            .is_selected_for_code(plain, &library));
        assert!(!ActionChoice::Macro(0).is_selected_for_code(plain, &library));

        // Offering the same fixed actions plus one entry per stored macro.
        let total: usize = groups.iter().map(|(_, choices)| choices.len()).sum();
        assert_eq!(total, FixedAction::ALL.len() + 2 + library.len());
    }

    #[test]
    fn macro_labels_resolve_names_release_modes_and_missing_entries() {
        let library = vec![
            test_macro("macro_1", vec![MacroEvent::key(0, 0x04, true)]),
            test_macro("macro_2", vec![MacroEvent::key(0, 0x05, true)]),
        ];
        let code = |index: u8, release: MacroRelease| {
            encode_macro_ref(MacroRef { index, release }).unwrap()
        };

        assert_eq!(action_selected_label_with_library(0, &library), "Unassigned");
        assert_eq!(action_selected_label_with_library(0x00A030, &library), "Unknown");
        assert_eq!(
            action_selected_label_with_library(code(0, MacroRelease::Regular), &library),
            "Macro macro_1 · Regular"
        );
        assert_eq!(
            action_selected_label_with_library(code(1, MacroRelease::ReleaseStop), &library),
            "Macro macro_2 · Release Stop"
        );
        assert_eq!(
            action_selected_label_with_library(code(1, MacroRelease::PressDown), &library),
            "Macro macro_2 · Press Down"
        );
        assert_eq!(
            action_selected_label_with_library(
                code(1, MacroRelease::ReleaseImmediately),
                &library
            ),
            "Macro macro_2 · Release Immediately"
        );
        assert_eq!(
            action_selected_label_with_library(code(1, MacroRelease::Repeat(3)), &library),
            "Macro macro_2 · 3 times"
        );
        assert_eq!(
            action_selected_label_with_library(code(2, MacroRelease::Regular), &library),
            "Macro #2 Regular (not in library)"
        );

        assert_eq!(
            code_display_with_library(code(0, MacroRelease::Regular), &library),
            "Macro macro_1 · Regular"
        );
        assert_eq!(
            code_display_with_library(0x123456, &library),
            "0x123456 (unknown)"
        );
        // Unsupported 70/71 shapes keep the raw unknown style and are preserved.
        assert_eq!(code_display_with_library(0x70FF04, &library), "0x70FF04 (unknown)");
        assert_eq!(code_display_with_library(0x710000, &library), "0x710000 (unknown)");
        assert!(macro_ref_display(0x70FF04, &library).is_none());

        assert_eq!(
            model::key_action_change_label_with_library(
                code(1, MacroRelease::ReleaseStop),
                &library
            ),
            "Macro macro_2 · Release Stop"
        );
        assert_eq!(
            model::key_action_change_label_with_library(code(0, MacroRelease::Regular), &[]),
            "Macro #0 Regular (not in library)"
        );
        assert_eq!(
            model::key_action_change_label_with_library(0x70FF04, &library),
            "0x70FF04 (unknown)"
        );
    }

    #[test]
    fn macro_release_combo_labels_match_the_original_app() {
        assert_eq!(macro_release_combo_label(MacroRelease::Regular), "Regular");
        assert_eq!(
            macro_release_combo_label(MacroRelease::ReleaseStop),
            "Release Stop"
        );
        assert_eq!(
            macro_release_combo_label(MacroRelease::PressDown),
            "Press Down"
        );
        assert_eq!(
            macro_release_combo_label(MacroRelease::ReleaseImmediately),
            "Release Immediately"
        );
        assert_eq!(
            macro_release_combo_label(MacroRelease::Repeat(1)),
            "Stop after the specified number of times"
        );
        assert_eq!(
            macro_release_combo_label(MacroRelease::Repeat(9)),
            "Stop after the specified number of times"
        );
        assert!(macro_release_same_variant(
            MacroRelease::Repeat(1),
            MacroRelease::Repeat(9)
        ));
        assert!(!macro_release_same_variant(
            MacroRelease::Regular,
            MacroRelease::Repeat(1)
        ));
        assert!(macro_release_same_variant(
            MacroRelease::ReleaseStop,
            MacroRelease::ReleaseStop
        ));
    }

    #[test]
    fn macro_key_choice_groups_offer_mouse_modifiers_and_curated_keys() {
        let groups = macro_key_choice_groups();
        let titles: Vec<&str> = groups.iter().map(|(title, _)| *title).collect();
        assert_eq!(&titles[..2], &["Mouse buttons", "Modifiers"]);
        let curated_titles: Vec<&str> = keyboard_key_groups().iter().map(|(t, _)| *t).collect();
        assert_eq!(&titles[2..], curated_titles.as_slice());

        assert_eq!(
            groups[0].1,
            vec![
                (MACRO_EVENT_MOUSE, 1, "Mouse Left".to_string()),
                (MACRO_EVENT_MOUSE, 2, "Mouse Right".to_string()),
                (MACRO_EVENT_MOUSE, 3, "Mouse Middle".to_string()),
            ]
        );
        assert_eq!(
            groups[1].1,
            vec![
                (MACRO_EVENT_KEYBOARD, 0xE0, "Ctrl".to_string()),
                (MACRO_EVENT_KEYBOARD, 0xE1, "Shift".to_string()),
                (MACRO_EVENT_KEYBOARD, 0xE2, "Alt".to_string()),
                (MACRO_EVENT_KEYBOARD, 0xE3, "Win".to_string()),
            ]
        );
        let total: usize = groups.iter().map(|(_, items)| items.len()).sum();
        assert_eq!(total, 3 + 4 + KEYBOARD_KEYS.len());
        for (code, button, _) in groups.iter().flat_map(|(_, items)| items.iter()) {
            let event = MacroEvent {
                delay_ms: 0,
                code: *code,
                button: *button,
                down: true,
            };
            assert!(validate_macro_event(&event).is_ok(), "{code} {button}");
        }
        assert_eq!(
            macro_editor_event_label(&MacroEvent::key(0, 0xE0, true)),
            "Ctrl"
        );
        assert_eq!(
            macro_editor_event_label(&MacroEvent::mouse(0, 1, true)),
            "Mouse Left"
        );
    }

    #[test]
    fn egui_keys_map_to_supported_macro_usages() {
        assert_eq!(egui_key_macro_usage(Key::A), Some(0x04));
        assert_eq!(egui_key_macro_usage(Key::Z), Some(0x1D));
        assert_eq!(egui_key_macro_usage(Key::Num0), Some(0x27));
        assert_eq!(egui_key_macro_usage(Key::Num9), Some(0x26));
        assert_eq!(egui_key_macro_usage(Key::Enter), Some(0x28));
        assert_eq!(egui_key_macro_usage(Key::Escape), Some(0x29));
        assert_eq!(egui_key_macro_usage(Key::Tab), Some(0x2B));
        assert_eq!(egui_key_macro_usage(Key::Space), Some(0x2C));
        assert_eq!(egui_key_macro_usage(Key::Equals), Some(0x2E));
        assert_eq!(egui_key_macro_usage(Key::Plus), Some(0x2E));
        assert_eq!(egui_key_macro_usage(Key::F1), Some(0x3A));
        assert_eq!(egui_key_macro_usage(Key::F12), Some(0x45));
        assert_eq!(egui_key_macro_usage(Key::PrintScreen), Some(0x46));
        assert_eq!(egui_key_macro_usage(Key::ArrowUp), Some(0x52));
        assert_eq!(egui_key_macro_usage(Key::ControlLeft), Some(0xE0));
        assert_eq!(egui_key_macro_usage(Key::ShiftLeft), Some(0xE1));
        assert_eq!(egui_key_macro_usage(Key::AltLeft), Some(0xE2));
        assert_eq!(egui_key_macro_usage(Key::SuperLeft), Some(0xE3));
        assert_eq!(egui_key_macro_usage(Key::ControlRight), Some(0xE4));
        assert_eq!(egui_key_macro_usage(Key::ShiftRight), Some(0xE5));
        assert_eq!(egui_key_macro_usage(Key::AltRight), Some(0xE6));
        assert_eq!(egui_key_macro_usage(Key::SuperRight), Some(0xE7));
        // Keys outside the supported table are skipped with the visible hint.
        assert_eq!(egui_key_macro_usage(Key::Colon), None);
        assert_eq!(egui_key_macro_usage(Key::Exclamationmark), None);
        assert_eq!(egui_key_macro_usage(Key::F13), None);
        assert_eq!(egui_key_macro_usage(Key::BrowserBack), None);
    }

    fn new_test_recorder() -> RecorderState {
        RecorderState {
            started: Instant::now(),
            base_elapsed_ms: 0.0,
            last_event_elapsed_ms: 0.0,
            events: Vec::new(),
            ignored_hint: None,
            cap_reached: false,
            capture_rect: None,
            mouse_down: [false; 3],
        }
    }

    #[test]
    fn recorder_push_event_measures_delay_clamps_and_stops_at_the_cap() {
        let mut rec = new_test_recorder();
        assert!(recorder_push_event(
            &mut rec,
            &[],
            true,
            None,
            &[],
            MACRO_EVENT_KEYBOARD,
            0x04,
            true,
            120.4
        ));
        assert_eq!(rec.events, vec![MacroEvent::key(120, 0x04, true)]);
        assert!(recorder_push_event(
            &mut rec,
            &[],
            true,
            None,
            &[],
            MACRO_EVENT_KEYBOARD,
            0x04,
            false,
            245.6
        ));
        assert_eq!(rec.events[1], MacroEvent::key(125, 0x04, false));
        // Delay clamps to 0..=65535.
        assert!(recorder_push_event(
            &mut rec,
            &[],
            true,
            None,
            &[],
            MACRO_EVENT_MOUSE,
            1,
            true,
            1_000_000.0
        ));
        assert_eq!(rec.events[2], MacroEvent::mouse(u16::MAX, 1, true));
        assert!(recorder_push_event(
            &mut rec,
            &[],
            true,
            None,
            &[],
            MACRO_EVENT_MOUSE,
            1,
            false,
            999_999.0
        ));
        assert_eq!(rec.events[3], MacroEvent::mouse(0, 1, false));

        // Fill a new macro up to the 512-byte payload cap.
        let mut capped = new_test_recorder();
        let mut pushed = 0usize;
        for index in 0..400u32 {
            let elapsed = f64::from(index) * 10.0 + 10.0;
            if recorder_push_event(
                &mut capped,
                &[],
                true,
                None,
                &[],
                MACRO_EVENT_KEYBOARD,
                0x04,
                true,
                elapsed,
            ) {
                pushed += 1;
            } else {
                break;
            }
        }
        assert!(capped.cap_reached);
        assert!(pushed > 0);
        let payload = build_macro_payload(&[Macro {
            guid: String::new(),
            name: String::new(),
            events: capped.events.clone(),
        }])
        .expect("captured events fit the cap");
        assert!(payload.len() <= MACRO_PAYLOAD_MAX);
        let mut over = capped.events.clone();
        over.push(MacroEvent::key(10, 0x04, true));
        assert!(build_macro_payload(&[Macro {
            guid: String::new(),
            name: String::new(),
            events: over,
        }])
        .is_err());
        // Once the cap is reached, nothing more is appended.
        let count = capped.events.len();
        assert!(!recorder_push_event(
            &mut capped,
            &[],
            true,
            None,
            &[],
            MACRO_EVENT_KEYBOARD,
            0x04,
            true,
            99_999.0
        ));
        assert_eq!(capped.events.len(), count);
    }

    #[test]
    fn recorder_events_fit_checks_replaced_and_new_library_entries() {
        let existing = test_macro(
            "macro_1",
            vec![
                MacroEvent::key(10, 0x04, true),
                MacroEvent::key(0, 0x04, false),
            ],
        );
        let library = vec![existing];

        assert!(recorder_events_fit(
            &library,
            false,
            Some(0),
            &[MacroEvent::key(5, 0x05, true)]
        ));
        assert!(recorder_events_fit(
            &library,
            true,
            None,
            &[MacroEvent::key(5, 0x05, true)]
        ));
        // Stale selection and empty replacement events do not fit.
        assert!(!recorder_events_fit(
            &library,
            false,
            Some(5),
            &[MacroEvent::key(5, 0x05, true)]
        ));
        assert!(!recorder_events_fit(&library, false, Some(0), &[]));

        // An over-cap editor draft is reported with a payload error.
        let too_many: Vec<MacroEvent> = (0..200)
            .map(|index| MacroEvent::key(10, 0x04, index % 2 == 0))
            .collect();
        assert!(macro_editor_payload_error(&library, false, Some(0), &too_many).is_some());
        assert!(macro_editor_payload_error(
            &library,
            false,
            Some(0),
            &[MacroEvent::key(0, 0x04, true)]
        )
        .is_none());
    }

    #[test]
    fn macro_editor_payload_error_rejects_empty_and_oversized_events() {
        let events = [MacroEvent::key(0, 0x04, true)];
        assert!(macro_editor_payload_error(&[], true, None, &events).is_none());
        // An invalid event (bad key usage) fails validation in payload build.
        let bad = [MacroEvent::key(0, 0x03, true)];
        assert!(macro_editor_payload_error(&[], true, None, &bad).is_some());
        // The library-full message is only for brand-new macros.
        let library: Vec<Macro> = (0..macro_store::MACRO_MAX_COUNT)
            .map(|index| test_macro(&format!("m{index}"), events.to_vec()))
            .collect::<Vec<_>>();
        assert!(build_macro_payload(&library).is_err());
        let err = macro_editor_payload_error(&library, true, None, &events)
            .expect("full library refuses a new macro");
        assert!(err.contains("delete one before adding another"), "{err}");
        // Replacing an existing macro is not blocked by the count check.
        let err = macro_editor_payload_error(&library, false, Some(0), &events)
            .expect("over-cap library still reports the payload error");
        assert!(!err.contains("delete one before adding another"), "{err}");
    }
}

fn save_png(path: &std::path::Path, image: &egui::ColorImage) {
    let [width, height] = image.resolution();
    let mut rgba = Vec::with_capacity(width * height * 4);
    for pixel in image.pixels() {
        let [r, g, b, a] = pixel.to_srgba_unmultiplied();
        rgba.extend_from_slice(&[r, g, b, a]);
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Err(e) = image::save_buffer(path, &rgba, width as u32, height as u32, image::ColorType::Rgba8) {
        eprintln!("screenshot save failed: {e}");
    }
}
