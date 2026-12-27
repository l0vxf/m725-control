//! Pure draft model for the GUI.
//!
//! Nothing here opens a device or draws anything. The UI edits a [`Draft`]
//! against the last block read from the mouse; [`Draft::review`] summarizes
//! pending changes, and the worker sends the target blocks when the user
//! clicks Apply.

use m725_cli::{diff_bytes, Backup, ByteDiff};
use m725_device::Snapshot;
use m725_protocol::settings::{
    DPI_CONFIRMED_MAX, DPI_CONFIRMED_MIN, DPI_FORMULA_MIN, DPI_STEP, PRESET_COUNT,
};
use m725_protocol::{
    action_display, action_support, build_macro_payload, decode_key_action, decode_macro_ref,
    encode_key_action, encode_macro_ref, is_unsupported_macro_code, macro_ref_display,
    macro_release_short_label, sleep_options, Debounce, KeyAction, KeyActionError, KeyMapBlock, KeyboardKey,
    KeyboardModifiers, Macro, MacroRef, MacroRelease, PollingRate, Preset, SettingsBlock, SleepField, Support,
    KEYMAP_RECORDS,
};

/// Key code for Left click (record 0's baseline function).
pub const LEFT_CLICK_CODE: u32 = 0x100100;

/// Highest DPI the GUI accepts (multiples of 50 in 50..=10,000). The protocol
/// and CLI still encode and decode up to the formula maximum 12,800.
pub const GUI_DPI_MAX: u32 = 10_000;

/// Factory DPI presets observed at first launch (`PROTOCOL.md` section 5.1).
pub const DEFAULT_PRESET_DPIS: [u32; PRESET_COUNT] = [400, 800, 1600, 2400, 4000];

/// Factory LED colours per DPI stage: red, blue, green, cyan, purple.
pub const DEFAULT_PRESET_RGBS: [[u8; 3]; PRESET_COUNT] = [
    [255, 0, 0],
    [0, 0, 255],
    [0, 255, 0],
    [0, 255, 255],
    [255, 0, 255],
];

/// First-launch active stage: Dpi3 (index 2).
pub const DEFAULT_ACTIVE_PRESET: u8 = 2;

/// Factory polling rate (500 Hz).
pub const DEFAULT_POLLING: PollingRate = PollingRate::Hz500;

/// Factory debounce (8 ms).
pub const DEFAULT_DEBOUNCE: Debounce = Debounce::Ms8;

/// Factory sleep timeouts in minutes for `SleepField::ALL` order.
pub const DEFAULT_SLEEP_MINUTES: [(SleepField, u8); 4] = [
    (SleepField::BtLevel1, 3),
    (SleepField::BtLevel2, 10),
    (SleepField::G24Level1, 3),
    (SleepField::G24Level2, 10),
];

/// Original first eight button records; records 8..41 are empty.
pub const DEFAULT_KEYMAP_CODES: [u32; 8] = [
    0x10_0100, // Left click
    0x10_0400, // Middle click
    0x10_0200, // Right click
    0x10_1000, // Forward
    0x10_0800, // Back
    0x13_0300, // DPI Cycle
    0xA0_3000, // Unknown factory code
    0xA0_3100, // Unknown factory code
];

/// A copy of `backup` with every editable field returned to factory defaults:
/// DPI presets (400/800/1,600/2,400/4,000, original colours, all enabled,
/// Dpi3 active), polling 500 Hz, debounce 8 ms, sleep timers 3/10/3/10 min,
/// and the first eight button records plus records 8..41 empty. Unknown
/// settings bytes, the descriptor block and the profile name are untouched.
/// Pure data helper: nothing is written to the mouse.
pub fn factory_default_backup(backup: &Backup) -> Backup {
    let mut out = backup.clone();
    out.settings
        .set_active_preset(DEFAULT_ACTIVE_PRESET)
        .expect("factory active preset must be valid");
    for index in 0..PRESET_COUNT {
        out.settings
            .set_preset_enabled(index, true)
            .expect("factory preset index must be valid");
        out.settings
            .set_preset_dpi(index, DEFAULT_PRESET_DPIS[index])
            .expect("factory DPI must be a confirmed value");
        out.settings
            .set_preset_rgb(index, DEFAULT_PRESET_RGBS[index])
            .expect("factory LED colour must be valid");
    }
    out.settings.set_polling(DEFAULT_POLLING);
    out.settings.set_debounce(DEFAULT_DEBOUNCE);
    for (field, minutes) in DEFAULT_SLEEP_MINUTES {
        out.settings
            .set_sleep_minutes(field, minutes)
            .expect("factory sleep timer must be a listed option");
    }
    for record in 0..KEYMAP_RECORDS {
        let code = DEFAULT_KEYMAP_CODES.get(record).copied().unwrap_or(0);
        out.keymap
            .set_code(record, code)
            .expect("factory button code must be valid");
    }
    out
}

/// Which part of the device a change belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeArea {
    Settings,
    Buttons,
}

/// One human-readable pending change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeLine {
    pub area: ChangeArea,
    pub text: String,
}

/// Summary of every pending change in a [`Draft`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewSummary {
    pub settings_changed: bool,
    /// True whenever the key-map block will be written, including a forced
    /// restore rewrite where read-back already equals the target.
    pub keymap_written: bool,
    pub changes: Vec<ChangeLine>,
    pub settings_diffs: Vec<ByteDiff>,
    pub keymap_diffs: Vec<ByteDiff>,
    pub warnings: Vec<String>,
    pub restore_from: Option<String>,
}

/// A pending edit against the last blocks read from the mouse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    base_settings: SettingsBlock,
    target_settings: SettingsBlock,
    base_keymap: KeyMapBlock,
    target_keymap: KeyMapBlock,
    force_keymap_write: bool,
    restore_from: Option<String>,
}

impl Draft {
    /// Start from a fresh device read: no pending changes.
    pub fn new(snapshot: &Snapshot) -> Self {
        Self {
            base_settings: snapshot.settings.clone(),
            target_settings: snapshot.settings.clone(),
            base_keymap: snapshot.keymap.clone(),
            target_keymap: snapshot.keymap.clone(),
            force_keymap_write: false,
            restore_from: None,
        }
    }

    /// Build a restore draft from a backup. The key-map block is always
    /// rewritten on apply, even when `op07` read-back already matches it,
    /// because read-back can be stale after an earlier `op09` write.
    pub fn from_backup(snapshot: &Snapshot, backup: &Backup, label: String) -> Self {
        Self {
            base_settings: snapshot.settings.clone(),
            target_settings: backup.settings.clone(),
            base_keymap: snapshot.keymap.clone(),
            target_keymap: backup.keymap.clone(),
            force_keymap_write: true,
            restore_from: Some(label),
        }
    }

    /// Throw away pending edits and return to the last read/written blocks.
    pub fn discard(&mut self) {
        self.target_settings = self.base_settings.clone();
        self.target_keymap = self.base_keymap.clone();
        self.force_keymap_write = false;
        self.restore_from = None;
    }

    // ---- read accessors -------------------------------------------------

    /// The settings block being edited (target).
    pub fn settings(&self) -> &SettingsBlock {
        &self.target_settings
    }

    /// The key-map block being edited (target).
    pub fn keymap(&self) -> &KeyMapBlock {
        &self.target_keymap
    }

    /// Settings target only when settings have pending changes.
    pub fn settings_target(&self) -> Option<&SettingsBlock> {
        self.settings_dirty().then_some(&self.target_settings)
    }

    /// Key-map target whenever the key map will be written (including a forced
    /// restore rewrite).
    pub fn keymap_target(&self) -> Option<&KeyMapBlock> {
        self.keymap_written().then_some(&self.target_keymap)
    }

    /// The key-map block as last read/written before this draft's edits.
    pub fn previous_keymap(&self) -> &KeyMapBlock {
        &self.base_keymap
    }

    pub fn polling(&self) -> Option<PollingRate> {
        self.target_settings.polling()
    }

    /// Polling rate as last read from the mouse, for "was" hints in the UI.
    pub fn base_polling(&self) -> Option<PollingRate> {
        self.base_settings.polling()
    }

    pub fn debounce(&self) -> Option<Debounce> {
        self.target_settings.debounce()
    }

    /// Debounce time as last read from the mouse, for "was" hints in the UI.
    pub fn base_debounce(&self) -> Option<Debounce> {
        self.base_settings.debounce()
    }

    /// Raw sleep timeout in minutes for `field` (bytes 77..=80).
    pub fn sleep_minutes(&self, field: SleepField) -> u8 {
        self.target_settings.sleep_minutes(field)
    }

    /// Sleep timeout as last read from the mouse, for "was" hints in the UI.
    pub fn base_sleep_minutes(&self, field: SleepField) -> u8 {
        self.base_settings.sleep_minutes(field)
    }

    pub fn active_preset_index(&self) -> u8 {
        self.target_settings.active_preset_index()
    }

    /// Active stage as last read from the mouse, for "was" hints in the UI.
    pub fn base_active_preset_index(&self) -> u8 {
        self.base_settings.active_preset_index()
    }

    pub fn preset(&self, index: usize) -> Result<Preset, m725_protocol::SettingsError> {
        self.target_settings.preset(index)
    }

    pub fn base_preset(&self, index: usize) -> Result<Preset, m725_protocol::SettingsError> {
        self.base_settings.preset(index)
    }

    // ---- dirty state ----------------------------------------------------

    pub fn settings_dirty(&self) -> bool {
        self.target_settings.as_bytes() != self.base_settings.as_bytes()
    }

    pub fn keymap_dirty(&self) -> bool {
        self.target_keymap.as_bytes() != self.base_keymap.as_bytes()
    }

    /// True when the key map will be written for any reason (edit or forced
    /// restore rewrite).
    pub fn keymap_written(&self) -> bool {
        self.keymap_dirty() || self.force_keymap_write
    }

    pub fn has_pending(&self) -> bool {
        self.settings_dirty() || self.keymap_written()
    }

    // ---- edits ----------------------------------------------------------

    pub fn set_polling(&mut self, rate: PollingRate) {
        self.target_settings.set_polling(rate);
    }

    /// Change debounce time (byte 81 only). All confirmed values are allowed.
    pub fn set_debounce(&mut self, debounce: Debounce) {
        self.target_settings.set_debounce(debounce);
    }

    /// Change one sleep timeout field to any option in that field's original
    /// option list. Values outside the list are rejected (and preserved as
    /// read); listed values outside the captured set use the unverified setter.
    pub fn set_sleep_minutes(&mut self, field: SleepField, minutes: u8) -> Result<(), String> {
        let Some(option) = sleep_options(field)
            .iter()
            .copied()
            .find(|option| option.minutes == minutes)
        else {
            let options = sleep_options(field)
                .iter()
                .map(|option| option.minutes.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(format!(
                "Sleep {}: {} min is not an option for {}; options are {}",
                field.label(),
                minutes,
                field.label(),
                options
            ));
        };
        let result = if option.confirmed {
            self.target_settings.set_sleep_minutes(field, minutes)
        } else {
            self.target_settings
                .set_sleep_minutes_unverified(field, minutes)
        };
        result.map_err(|e| {
            format!(
                "could not set Sleep {} to {} min: {e:?}",
                field.label(),
                minutes
            )
        })
    }

    pub fn set_active_preset(&mut self, index: usize) -> Result<(), String> {
        if index >= PRESET_COUNT {
            return Err(format!("preset index must be 0..=4 (got {index})"));
        }
        self.target_settings
            .set_active_preset(index as u8)
            .map_err(|e| format!("could not set active preset: {e:?}"))
    }

    pub fn set_preset_enabled(&mut self, index: usize, enabled: bool) -> Result<(), String> {
        check_preset_index(index)?;
        self.target_settings
            .set_preset_enabled(index, enabled)
            .map_err(|e| format!("could not change Dpi{} enabled state: {e:?}", index + 1))
    }

    /// Change one preset's DPI: multiples of 50 in 50..=GUI_DPI_MAX (10,000).
    pub fn set_preset_dpi(&mut self, index: usize, dpi: u32) -> Result<(), String> {
        check_preset_index(index)?;
        if dpi % DPI_STEP != 0 {
            return Err(format!("DPI {dpi} is not a multiple of 50"));
        }
        if !(DPI_FORMULA_MIN..=GUI_DPI_MAX).contains(&dpi) {
            return Err(format!(
                "DPI {dpi} is outside the range {DPI_FORMULA_MIN}..={GUI_DPI_MAX}"
            ));
        }
        let confirmed = (DPI_CONFIRMED_MIN..=DPI_CONFIRMED_MAX).contains(&dpi);
        let result = if confirmed {
            self.target_settings.set_preset_dpi(index, dpi)
        } else {
            self.target_settings.set_preset_dpi_unverified(index, dpi)
        };
        result.map_err(|e| {
            format!(
                "could not set Dpi{} DPI to {dpi} (range {DPI_FORMULA_MIN}..={GUI_DPI_MAX}, \
                 multiples of 50): {}",
                index + 1,
                dpi_error_text(e)
            )
        })
    }

    /// Change one preset's LED colour.
    pub fn set_preset_rgb(&mut self, index: usize, rgb: [u8; 3]) -> Result<(), String> {
        check_preset_index(index)?;
        self.target_settings
            .set_preset_rgb(index, rgb)
            .map_err(|e| format!("could not set Dpi{} LED colour: {e:?}", index + 1))
    }

    /// Reassign one key-map record to a typed action. Unknown factory codes
    /// are preserved on read and can never be written; every decodable action
    /// is allowed.
    pub fn set_action(&mut self, record: usize, action: KeyAction) -> Result<(), String> {
        if record >= KEYMAP_RECORDS {
            return Err(format!(
                "record must be 0..={} (got {record})",
                KEYMAP_RECORDS - 1
            ));
        }
        let code = encode_key_action(action).map_err(key_action_error_text)?;
        self.target_keymap
            .set_code(record, code)
            .map_err(|e| format!("could not change record {record}: {e:?}"))
    }

    /// Reassign one key-map record to a Fire key sequence.
    pub fn set_fire(&mut self, record: usize, interval_ms: u8, count: u8) -> Result<(), String> {
        self.set_action(record, KeyAction::Fire { interval_ms, count })
    }

    /// Reassign one key-map record to a standard keyboard key with modifiers.
    pub fn set_keyboard(
        &mut self,
        record: usize,
        modifiers: KeyboardModifiers,
        key: KeyboardKey,
    ) -> Result<(), String> {
        self.set_action(record, KeyAction::Keyboard { modifiers, key })
    }

    /// Reassign one key-map record to a known key code. Unknown codes are
    /// preserved on read and can never be written; gating delegates to
    /// [`Draft::set_action`].
    pub fn set_key(&mut self, record: usize, code: u32) -> Result<(), String> {
        let Some(action) = decode_key_action(code) else {
            return Err(format!(
                "unknown key code 0x{code:06X}: only known actions can be written"
            ));
        };
        self.set_action(record, action)
    }

    // ---- macro assignments ----------------------------------------------

    /// Assign macro `index` (0-based order of the local library, which is the
    /// upload list order) to `record` with a release mode (`70 II MM` for the
    /// four fixed modes, `71 II NN` for Repeat). Macro key-map codes are
    /// written only through this method; [`Draft::set_action`] and
    /// [`Draft::set_key`] never produce them.
    pub fn set_macro_assignment(
        &mut self,
        record: usize,
        index: u8,
        release: MacroRelease,
    ) -> Result<(), String> {
        if record >= KEYMAP_RECORDS {
            return Err(format!(
                "record must be 0..={} (got {record})",
                KEYMAP_RECORDS - 1
            ));
        }
        let code = encode_macro_ref(MacroRef { index, release })
            .map_err(|e| format!("could not encode macro assignment: {e}"))?;
        self.target_keymap
            .set_code(record, code)
            .map_err(|e| format!("could not change record {record}: {e:?}"))
    }

    /// Every record in the current key-map draft that references macro
    /// `index`, with its release mode, in record order.
    pub fn macro_usage(&self, index: u8) -> Vec<(usize, MacroRelease)> {
        let mut out = Vec::new();
        for record in 0..KEYMAP_RECORDS {
            let code = self.target_keymap.code(record).unwrap_or(0);
            if let Some(reference) = decode_macro_ref(code) {
                if reference.index == index {
                    out.push((record, reference.release));
                }
            }
        }
        out
    }

    /// True when the current key-map draft holds at least one decodable macro
    /// reference (`70 II MM` / `71 II NN`). Unsupported `70`/`71` shapes and
    /// unknown codes do not count.
    pub fn has_macro_refs_in_target(&self) -> bool {
        (0..KEYMAP_RECORDS).any(|record| {
            decode_macro_ref(self.target_keymap.code(record).unwrap_or(0)).is_some()
        })
    }

    /// Apply a local library deletion to the draft key map: every record
    /// referring to `deleted_index` is reset to that record's factory default
    /// (`DEFAULT_KEYMAP_CODES[record]` for 0..7, `0x000000` for 8..41), and
    /// every valid macro reference above it shifts down by one. Unsupported
    /// `70`/`71` shapes and unknown codes are left exactly as they are.
    /// Returns how many records were reset because they used the deleted
    /// macro. Pure draft edit: the mouse is written only through Apply.
    pub fn apply_macro_deleted(&mut self, deleted_index: usize) -> usize {
        let mut reset = 0usize;
        for record in 0..KEYMAP_RECORDS {
            let code = self.target_keymap.code(record).unwrap_or(0);
            let Some(reference) = decode_macro_ref(code) else {
                continue;
            };
            let index = reference.index as usize;
            if index == deleted_index {
                let default = DEFAULT_KEYMAP_CODES.get(record).copied().unwrap_or(0);
                let _ = self.target_keymap.set_code(record, default);
                reset += 1;
            } else if index > deleted_index {
                let shifted = MacroRef {
                    index: (index - 1) as u8,
                    release: reference.release,
                };
                if let Ok(new_code) = encode_macro_ref(shifted) {
                    let _ = self.target_keymap.set_code(record, new_code);
                }
            }
        }
        reset
    }

    /// True when a macro-list upload is pending: the current library payload
    /// differs from `applied_library` (the library as of load or the last
    /// successful upload) and the key-map draft contains at least one valid
    /// macro reference. Unassigned library edits are never pending.
    pub fn macro_upload_pending(&self, library: &[Macro], applied_library: &[Macro]) -> bool {
        self.has_macro_refs_in_target() && macro_payload_changed(library, applied_library)
    }

    /// Decide what (if anything) to upload with `op15` for the next Apply
    /// (design section 5.5). Pure: returns the payload bytes or an inline
    /// error; nothing is sent here.
    ///
    /// 1. When the key map will be written:
    ///    - any `70`/`71` code that is not a valid reference to an existing
    ///      library macro (index out of range or unsupported shape) refuses
    ///      the apply, naming the record;
    ///    - any valid reference attaches the whole library payload (even when
    ///      the library did not change, mirroring the captured re-sends);
    ///    - no references -> no upload (removing the last assignment writes
    ///      only the key map).
    /// 2. Otherwise only a pending macro upload is attached.
    pub fn plan_macro_upload(
        &self,
        library: &[Macro],
        applied_library: &[Macro],
    ) -> Result<Option<Vec<u8>>, String> {
        let writing_keymap = self.keymap_written();
        let mut has_valid_ref = false;
        if writing_keymap {
            for record in 0..KEYMAP_RECORDS {
                let code = self.target_keymap.code(record).unwrap_or(0);
                let is_macro_family = decode_macro_ref(code).is_some() || is_unsupported_macro_code(code);
                if !is_macro_family {
                    continue;
                }
                let physical = record_physical_label(record);
                match decode_macro_ref(code) {
                    Some(reference) => {
                        if reference.index as usize >= library.len() {
                            return Err(format!(
                                "Button {record} ({physical}) is assigned macro #{} ({}), which is not in the local macro library. Create or import that macro, or reassign the button, before applying.",
                                reference.index,
                                macro_release_short_label(reference.release)
                            ));
                        }
                        has_valid_ref = true;
                    }
                    None => {
                        return Err(format!(
                            "Button {record} ({physical}) holds unsupported macro code 0x{code:06X}, which cannot be written. Reassign the button before applying."
                        ));
                    }
                }
            }
        }
        let want_upload = if writing_keymap {
            has_valid_ref
        } else {
            self.macro_upload_pending(library, applied_library)
        };
        if !want_upload {
            return Ok(None);
        }
        build_macro_payload(library)
            .map(Some)
            .map_err(|e| format!("Cannot upload the macro list: {e}. Shorten the macro list before applying."))
    }

    // ---- factory defaults ----------------------------------------------

    /// Load the factory DPI presets into the draft as pending edits: 400,
    /// 800, 1,600, 2,400 and 4,000 DPI with their original LED colours, all
    /// enabled, Dpi3 active. The unknown second DPI u16 stays as read.
    pub fn restore_preset_defaults(&mut self) -> Result<(), String> {
        self.set_active_preset(DEFAULT_ACTIVE_PRESET as usize)?;
        for index in 0..PRESET_COUNT {
            self.set_preset_enabled(index, true)?;
            self.set_preset_dpi(index, DEFAULT_PRESET_DPIS[index])?;
            self.set_preset_rgb(index, DEFAULT_PRESET_RGBS[index])?;
        }
        Ok(())
    }

    /// Load the factory polling rate (500 Hz), debounce (8 ms) and sleep
    /// timers (3 / 10 / 3 / 10 min) into the draft as pending edits.
    pub fn restore_performance_defaults(&mut self) -> Result<(), String> {
        self.set_polling(DEFAULT_POLLING);
        self.set_debounce(DEFAULT_DEBOUNCE);
        for (field, minutes) in DEFAULT_SLEEP_MINUTES {
            self.set_sleep_minutes(field, minutes)?;
        }
        Ok(())
    }

    /// Load the original button map into the draft as pending edits: the
    /// first eight records back to their factory codes and records 8..41
    /// empty.
    pub fn restore_button_defaults(&mut self) -> Result<(), String> {
        for record in 0..KEYMAP_RECORDS {
            let code = DEFAULT_KEYMAP_CODES.get(record).copied().unwrap_or(0);
            self.target_keymap
                .set_code(record, code)
                .map_err(|e| format!("could not restore record {record}: {e:?}"))?;
        }
        Ok(())
    }

    /// Load the factory defaults for every mouse page as pending edits.
    pub fn restore_all_defaults(&mut self) -> Result<(), String> {
        self.restore_preset_defaults()?;
        self.restore_performance_defaults()?;
        self.restore_button_defaults()
    }

    // ---- review ---------------------------------------------------------

    /// Summarize every pending change (macro references show as
    /// `(not in library)` because no library is supplied; the app calls
    /// [`Draft::review_with_library`]).
    pub fn review(&self) -> ReviewSummary {
        self.review_with_library(&[])
    }

    /// Summarize every pending change, resolving button macro references
    /// against `library` for review labels.
    pub fn review_with_library(&self, library: &[Macro]) -> ReviewSummary {
        let mut changes = Vec::new();

        if self.base_settings.polling_raw() != self.target_settings.polling_raw() {
            changes.push(ChangeLine {
                area: ChangeArea::Settings,
                text: format!(
                    "Polling rate: {} → {}",
                    polling_label(self.base_settings.polling(), self.base_settings.polling_raw()),
                    polling_label(self.target_settings.polling(), self.target_settings.polling_raw()),
                ),
            });
        }

        if self.base_settings.debounce_raw() != self.target_settings.debounce_raw() {
            changes.push(ChangeLine {
                area: ChangeArea::Settings,
                text: format!(
                    "Debounce: {} → {}",
                    debounce_label(self.base_settings.debounce(), self.base_settings.debounce_raw()),
                    debounce_label(self.target_settings.debounce(), self.target_settings.debounce_raw()),
                ),
            });
        }

        for field in SleepField::ALL {
            let base = self.base_settings.sleep_minutes(field);
            let target = self.target_settings.sleep_minutes(field);
            if base == target {
                continue;
            }
            changes.push(ChangeLine {
                area: ChangeArea::Settings,
                text: format!(
                    "Sleep {}: {} → {}",
                    field.label(),
                    sleep_minutes_label(field, base),
                    sleep_minutes_label(field, target),
                ),
            });
        }

        if self.base_settings.active_preset_index() != self.target_settings.active_preset_index() {
            changes.push(ChangeLine {
                area: ChangeArea::Settings,
                text: format!(
                    "Active stage: {} → {}",
                    active_label(self.base_settings.active_preset_index()),
                    active_label(self.target_settings.active_preset_index()),
                ),
            });
        }

        for index in 0..PRESET_COUNT {
            let (Ok(base), Ok(target)) = (self.base_settings.preset(index), self.target_settings.preset(index))
            else {
                continue;
            };
            let name = format!("Dpi{}", index + 1);
            if base.enabled_raw != target.enabled_raw {
                changes.push(ChangeLine {
                    area: ChangeArea::Settings,
                    text: format!(
                        "{name}: {} → {}",
                        enabled_label(base.enabled_raw),
                        enabled_label(target.enabled_raw)
                    ),
                });
            }
            if base.dpi_encoded != target.dpi_encoded {
                changes.push(ChangeLine {
                    area: ChangeArea::Settings,
                    text: format!(
                        "{name} DPI: {} → {}",
                        dpi_label(base.dpi, base.dpi_encoded),
                        dpi_label(target.dpi, target.dpi_encoded)
                    ),
                });
            }
            if base.rgb != target.rgb {
                changes.push(ChangeLine {
                    area: ChangeArea::Settings,
                    text: format!(
                        "{name} LED: {} → {}",
                        rgb_hex(base.rgb),
                        rgb_hex(target.rgb)
                    ),
                });
            }
        }

        for record in 0..KEYMAP_RECORDS {
            let base = self.base_keymap.code(record).unwrap_or(0);
            let target = self.target_keymap.code(record).unwrap_or(0);
            if base == target {
                continue;
            }
            changes.push(ChangeLine {
                area: ChangeArea::Buttons,
                text: format!(
                    "Button {record} ({}): {} → {}",
                    record_physical_label(record),
                    key_action_change_label_with_library(base, library),
                    key_action_change_label_with_library(target, library)
                ),
            });
        }

        if self.force_keymap_write && !self.keymap_dirty() {
            changes.push(ChangeLine {
                area: ChangeArea::Buttons,
                text: "Button map: rewrite the backup block (read-back may be stale)".into(),
            });
        }

        let mut warnings = Vec::new();
        if self.keymap_written() {
            warnings.push(
                "Button-map read-back is unreliable on this mouse: after a write the mapping takes effect \
                 and persists, but the mouse keeps returning the previous block. Read-back cannot confirm \
                 the new mapping — verify by pressing the button."
                    .into(),
            );
        }
        if self.base_keymap.code(0).unwrap_or(0) != self.target_keymap.code(0).unwrap_or(0)
            && self.target_keymap.code(0).unwrap_or(0) != LEFT_CLICK_CODE
        {
            warnings.push(
                "Record 0 is normally Left click. Changing it may leave no button mapped to left click; \
                 make sure another button is assigned Left click before applying."
                    .into(),
            );
        }

        ReviewSummary {
            settings_changed: self.settings_dirty(),
            keymap_written: self.keymap_written(),
            changes,
            settings_diffs: diff_bytes(self.base_settings.as_bytes(), self.target_settings.as_bytes()),
            keymap_diffs: diff_bytes(self.base_keymap.as_bytes(), self.target_keymap.as_bytes()),
            warnings,
            restore_from: self.restore_from.clone(),
        }
    }
}

fn check_preset_index(index: usize) -> Result<(), String> {
    if index >= PRESET_COUNT {
        return Err(format!("preset index must be 0..=4 (Dpi1..Dpi5), got {index}"));
    }
    Ok(())
}

fn dpi_error_text(e: m725_protocol::SettingsError) -> String {
    match e {
        m725_protocol::SettingsError::Dpi(m725_protocol::DpiError::NotMultipleOf50(v)) => {
            format!("{v} is not a multiple of 50")
        }
        m725_protocol::SettingsError::Dpi(m725_protocol::DpiError::OutOfRange(v)) => {
            format!("{v} is outside {}..={}", DPI_FORMULA_MIN, GUI_DPI_MAX)
        }
        m725_protocol::SettingsError::Dpi(m725_protocol::DpiError::Unverified(v)) => {
            format!("{v} is outside the confirmed range 400..=4050")
        }
        other => format!("{other:?}"),
    }
}

fn key_action_error_text(e: KeyActionError) -> String {
    match e {
        KeyActionError::FireZeroInterval => {
            "Fire interval must be non-zero (1..=255 ms)".into()
        }
        KeyActionError::FireZeroCount => "Fire key count must be non-zero (1..=255 keys)".into(),
        KeyActionError::KeyboardModifierBits(bits) => format!(
            "invalid keyboard modifier bits 0x{bits:02X}; only Ctrl, Shift, Alt and Win bits \
             (0x00..=0x0F) are supported"
        ),
        KeyActionError::KeyboardUsage(usage) => format!(
            "unsupported keyboard usage 0x{usage:02X}; only keys in the standard keyboard table \
             can be written"
        ),
    }
}

// ---------------------------------------------------------------------------
// Labels / formatting
// ---------------------------------------------------------------------------

/// Insert thousands separators into an integer (`4050` -> `4,050`).
pub fn format_thousands(value: u32) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Friendly label for a fixed-action key code, or `"Unknown"`.
///
/// Kept for the existing UI: only captured fixed actions have labels here;
/// Fire, keyboard, macro and unknown codes return `"Unknown"`.
pub fn key_code_display(code: u32) -> &'static str {
    match decode_key_action(code) {
        Some(KeyAction::Fixed(fixed)) => fixed.display(),
        _ => "Unknown",
    }
}

/// Display label for any key code: `"Unassigned"` for zero, the decoded action
/// display for supported actions, otherwise `"Unknown"` (macro codes without
/// a library stay `"Unknown"` here; see [`key_action_display_with_library`]).
pub fn key_action_display(code: u32) -> String {
    if code == 0 {
        return "Unassigned".into();
    }
    match decode_key_action(code) {
        Some(action) => action_display(action),
        None => "Unknown".into(),
    }
}

/// Display label for any key code with the local macro library: `"Unassigned"`
/// for zero, the decoded action display for supported actions, the macro row
/// label (`Macro <name> · <release>` or `Macro #<index> <release> (not in
/// library)`) for valid macro references, otherwise `"Unknown"`. Unsupported
/// `70`/`71` shapes keep `"Unknown"` and are preserved as read.
pub fn key_action_display_with_library(code: u32, library: &[Macro]) -> String {
    if code == 0 {
        return "Unassigned".into();
    }
    if let Some(display) = macro_ref_display(code, library) {
        return display;
    }
    match decode_key_action(code) {
        Some(action) => action_display(action),
        None => "Unknown".into(),
    }
}

/// Evidence level for any key code, or `None` for zero/unsupported codes.
pub fn key_action_support(code: u32) -> Option<Support> {
    if code == 0 {
        return None;
    }
    decode_key_action(code).map(action_support)
}

/// Review label for a key code: `"Empty"` for zero, the decoded action display
/// for supported actions, otherwise `"0xNNNNNN (unknown)"`.
pub fn key_action_change_label(code: u32) -> String {
    if code == 0 {
        "Empty".into()
    } else if let Some(action) = decode_key_action(code) {
        action_display(action)
    } else {
        format!("0x{code:06X} (unknown)")
    }
}

/// Review/action-bar label for a key code with the local macro library:
/// `"Empty"` for zero, the decoded action display for supported actions, the
/// macro row label for valid macro references, otherwise `0xNNNNNN (unknown)`.
pub fn key_action_change_label_with_library(code: u32, library: &[Macro]) -> String {
    if code == 0 {
        "Empty".into()
    } else if let Some(display) = macro_ref_display(code, library) {
        display
    } else if let Some(action) = decode_key_action(code) {
        action_display(action)
    } else {
        format!("0x{code:06X} (unknown)")
    }
}

/// True when the macro list payload built from `library` differs from the
/// payload built from `applied_library`. Names and ids are local-only, so a
/// pure rename never counts as a change; reordering, adding, removing or
/// editing steps does. Two over-limit/empty libraries compare as unchanged so
/// no spurious pending upload appears.
pub fn macro_payload_changed(library: &[Macro], applied_library: &[Macro]) -> bool {
    match (build_macro_payload(library), build_macro_payload(applied_library)) {
        (Ok(current), Ok(applied)) => current != applied,
        (Err(_), Err(_)) => false,
        _ => true,
    }
}

/// Friendly physical label for the first eight records.
pub fn record_physical_label(index: usize) -> String {
    match index {
        0 => "Left click".into(),
        1 => "Middle click".into(),
        2 => "Right click".into(),
        3 => "Forward side button".into(),
        4 => "Back side button".into(),
        5 => "DPI cycle button".into(),
        other => format!("Record {other}"),
    }
}

/// Uppercase `#RRGGBB`.
pub fn rgb_hex(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

fn polling_label(rate: Option<PollingRate>, raw: u8) -> String {
    match rate {
        Some(r) => format!("{} Hz", format_thousands(r.hz() as u32)),
        None => format!("unknown (0x{raw:02X})"),
    }
}

fn debounce_label(debounce: Option<Debounce>, raw: u8) -> String {
    match debounce {
        Some(d) => format!("{} ms", d.ms()),
        None => format!("unknown (0x{raw:02X})"),
    }
}

fn sleep_minutes_label(field: SleepField, minutes: u8) -> String {
    if sleep_options(field)
        .iter()
        .any(|option| option.minutes == minutes)
    {
        format!("{minutes} min")
    } else {
        format!("{minutes} min (unlisted, preserved)")
    }
}

fn active_label(index: u8) -> String {
    if (index as usize) < PRESET_COUNT {
        format!("Dpi{}", index + 1)
    } else {
        format!("invalid ({index})")
    }
}

fn enabled_label(raw: u8) -> String {
    match raw {
        0x00 => "disabled".into(),
        0x01 => "enabled".into(),
        other => format!("byte 0x{other:02X}"),
    }
}

fn dpi_label(decoded: Option<u32>, encoded: u16) -> String {
    match decoded {
        Some(dpi) => format_thousands(dpi),
        None => format!("invalid encoding 0x{encoded:04X}"),
    }
}
