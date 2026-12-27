//! 86-byte settings block (`op05` read / `op06` write).
//!
//! Reference: `PROTOCOL.md` section 5.1. All offsets below are absolute
//! offsets inside the 86-byte block.

use crate::ops::SETTINGS_LEN;

/// Polling-rate code byte (`0x00` = 125 Hz, `0x01` = 250 Hz, `0x02` = 500 Hz,
/// `0x03` = 1000 Hz, CONFIRMED).
pub const POLLING_OFFSET: usize = 11;
/// Active DPI preset index, 0-based (`0` = Dpi1 ... `4` = Dpi5, CONFIRMED).
pub const ACTIVE_PRESET_OFFSET: usize = 12;
/// First 9-byte DPI preset record starts here.
pub const PRESET_BASE: usize = 14;
/// Each preset record is 9 bytes: enabled, 00, DPI u16, second u16, R, G, B.
pub const PRESET_RECORD_LEN: usize = 9;
/// Number of DPI presets (Dpi1..Dpi5).
pub const PRESET_COUNT: usize = 5;

/// Bluetooth Level 1 sleep timeout, direct minutes (`u8`, PROTOCOL.md 5.1).
pub const SLEEP_BT_L1_OFFSET: usize = 77;
/// Bluetooth Level 2 sleep timeout, direct minutes (`u8`, PROTOCOL.md 5.1).
pub const SLEEP_BT_L2_OFFSET: usize = 78;
/// 2.4G Level 1 sleep timeout, direct minutes (`u8`, PROTOCOL.md 5.1).
pub const SLEEP_G24_L1_OFFSET: usize = 79;
/// 2.4G Level 2 sleep timeout, direct minutes (`u8`, PROTOCOL.md 5.1).
pub const SLEEP_G24_L2_OFFSET: usize = 80;
/// Debounce code byte (`0x00` = 6 ms, `0x01` = 8 ms, `0x02` = 12 ms, CONFIRMED).
pub const DEBOUNCE_OFFSET: usize = 81;

// Relative offsets inside a 9-byte preset record.
const REL_ENABLED: usize = 0;
const REL_DPI: usize = 2;
const REL_SECOND: usize = 4;
const REL_RGB: usize = 6;

/// Bytes that every captured `op06` write carried as `0x03`, while the launch
/// `op05` read returned `0x00` there. `write_bytes` applies the captured write
/// template to these bytes; see PROTOCOL.md section 5.1.
pub const WRITE_TEMPLATE_OFFSETS: [usize; 4] = [61, 62, 70, 71];
pub const WRITE_TEMPLATE_BYTE: u8 = 0x03;

/// DPI values are UI values in steps of 50.
pub const DPI_STEP: u32 = 50;
/// Strict write range: values seen on the wire (400..=4050 step 50).
pub const DPI_CONFIRMED_MIN: u32 = 400;
pub const DPI_CONFIRMED_MAX: u32 = 4050;
/// Range representable by the formula (`k = DPI/50 - 1` must fit in one byte).
pub const DPI_FORMULA_MIN: u32 = 50;
pub const DPI_FORMULA_MAX: u32 = 12800;

/// Error from encoding or accepting a DPI value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DpiError {
    /// Not a multiple of 50; formula behaviour for these is UNVERIFIED.
    NotMultipleOf50(u32),
    /// Outside the range the byte formula can represent (50..=12800, step 50).
    OutOfRange(u32),
    /// Valid multiple of 50 inside the formula range, but outside the values
    /// confirmed on the wire (400..=4050). Only allowed by `*_unverified`.
    Unverified(u32),
}

/// Error from accepting a sleep timeout value (minutes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SleepError {
    /// The value is not in the original UI option list for `field`.
    NotAnOption { field: SleepField, minutes: u8 },
    /// The value is in the original UI list but was never captured on the
    /// wire; only `set_sleep_minutes_unverified` accepts it.
    NotCaptured { field: SleepField, minutes: u8 },
}

/// Error from a settings-block field setter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    InvalidPresetIndex(usize),
    InvalidActivePreset(u8),
    Dpi(DpiError),
    Sleep(SleepError),
}

impl From<DpiError> for SettingsError {
    fn from(e: DpiError) -> Self {
        SettingsError::Dpi(e)
    }
}

impl From<SleepError> for SettingsError {
    fn from(e: SleepError) -> Self {
        SettingsError::Sleep(e)
    }
}

/// Polling rate codes confirmed on the wire (`0x00..=0x03`). Other codes are
/// UNKNOWN; a read block carrying one keeps it verbatim and reports
/// `polling() == None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollingRate {
    Hz125,
    Hz250,
    Hz500,
    Hz1000,
}

impl PollingRate {
    pub fn code(self) -> u8 {
        match self {
            PollingRate::Hz125 => 0x00,
            PollingRate::Hz250 => 0x01,
            PollingRate::Hz500 => 0x02,
            PollingRate::Hz1000 => 0x03,
        }
    }

    pub fn hz(self) -> u16 {
        match self {
            PollingRate::Hz125 => 125,
            PollingRate::Hz250 => 250,
            PollingRate::Hz500 => 500,
            PollingRate::Hz1000 => 1000,
        }
    }

    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0x00 => Some(PollingRate::Hz125),
            0x01 => Some(PollingRate::Hz250),
            0x02 => Some(PollingRate::Hz500),
            0x03 => Some(PollingRate::Hz1000),
            _ => None,
        }
    }
}

/// Debounce codes confirmed on the wire (byte 81): `0x00` = 6 ms, `0x01` = 8 ms,
/// `0x02` = 12 ms. Other codes are UNKNOWN; a read block keeps them verbatim and
/// reports `debounce() == None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Debounce {
    Ms6,
    Ms8,
    Ms12,
}

impl Debounce {
    pub fn code(self) -> u8 {
        match self {
            Debounce::Ms6 => 0x00,
            Debounce::Ms8 => 0x01,
            Debounce::Ms12 => 0x02,
        }
    }

    pub fn ms(self) -> u16 {
        match self {
            Debounce::Ms6 => 6,
            Debounce::Ms8 => 8,
            Debounce::Ms12 => 12,
        }
    }

    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0x00 => Some(Debounce::Ms6),
            0x01 => Some(Debounce::Ms8),
            0x02 => Some(Debounce::Ms12),
            _ => None,
        }
    }
}

/// One of the four sleep timer fields in the settings tail (bytes 77..=80).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepField {
    BtLevel1,
    BtLevel2,
    G24Level1,
    G24Level2,
}

impl SleepField {
    pub const ALL: [SleepField; 4] = [
        SleepField::BtLevel1,
        SleepField::BtLevel2,
        SleepField::G24Level1,
        SleepField::G24Level2,
    ];

    pub fn offset(self) -> usize {
        match self {
            SleepField::BtLevel1 => SLEEP_BT_L1_OFFSET,
            SleepField::BtLevel2 => SLEEP_BT_L2_OFFSET,
            SleepField::G24Level1 => SLEEP_G24_L1_OFFSET,
            SleepField::G24Level2 => SLEEP_G24_L2_OFFSET,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SleepField::BtLevel1 => "Bluetooth Level 1",
            SleepField::BtLevel2 => "Bluetooth Level 2",
            SleepField::G24Level1 => "2.4G Level 1",
            SleepField::G24Level2 => "2.4G Level 2",
        }
    }
}

/// One sleep timeout option: direct minutes and whether it was captured on
/// the wire (confirmed) or only comes from the original UI option list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SleepOption {
    pub minutes: u8,
    pub confirmed: bool,
}

const SLEEP_BT_L1_OPTIONS: [SleepOption; 6] = [
    SleepOption { minutes: 1, confirmed: false },
    SleepOption { minutes: 2, confirmed: false },
    SleepOption { minutes: 3, confirmed: true },
    SleepOption { minutes: 5, confirmed: true },
    SleepOption { minutes: 10, confirmed: true },
    SleepOption { minutes: 15, confirmed: true },
];
const SLEEP_BT_L2_OPTIONS: [SleepOption; 7] = [
    SleepOption { minutes: 1, confirmed: false },
    SleepOption { minutes: 2, confirmed: false },
    SleepOption { minutes: 3, confirmed: false },
    SleepOption { minutes: 5, confirmed: false },
    SleepOption { minutes: 10, confirmed: true },
    SleepOption { minutes: 15, confirmed: true },
    SleepOption { minutes: 30, confirmed: true },
];
const SLEEP_G24_L1_OPTIONS: [SleepOption; 6] = [
    SleepOption { minutes: 1, confirmed: false },
    SleepOption { minutes: 2, confirmed: false },
    SleepOption { minutes: 3, confirmed: true },
    SleepOption { minutes: 5, confirmed: true },
    SleepOption { minutes: 10, confirmed: false },
    SleepOption { minutes: 15, confirmed: false },
];
const SLEEP_G24_L2_OPTIONS: [SleepOption; 7] = [
    SleepOption { minutes: 1, confirmed: false },
    SleepOption { minutes: 2, confirmed: false },
    SleepOption { minutes: 3, confirmed: false },
    SleepOption { minutes: 5, confirmed: false },
    SleepOption { minutes: 10, confirmed: true },
    SleepOption { minutes: 15, confirmed: true },
    SleepOption { minutes: 30, confirmed: false },
];

/// Fixed original UI option list for `field`, in display order.
pub fn sleep_options(field: SleepField) -> &'static [SleepOption] {
    match field {
        SleepField::BtLevel1 => &SLEEP_BT_L1_OPTIONS,
        SleepField::BtLevel2 => &SLEEP_BT_L2_OPTIONS,
        SleepField::G24Level1 => &SLEEP_G24_L1_OPTIONS,
        SleepField::G24Level2 => &SLEEP_G24_L2_OPTIONS,
    }
}

/// Encode a DPI value with the confirmed formula
/// `encoded = 0x0101 * (DPI/50 - 1) = 257 * (DPI/50 - 1)`.
///
/// Only accepts values confirmed on the wire: multiples of 50 in 400..=4050.
/// Anything else is rejected (`NotMultipleOf50`, `OutOfRange` or `Unverified`).
pub fn encode_dpi(dpi: u32) -> Result<u16, DpiError> {
    let encoded = encode_dpi_unverified(dpi)?;
    if !(DPI_CONFIRMED_MIN..=DPI_CONFIRMED_MAX).contains(&dpi) {
        return Err(DpiError::Unverified(dpi));
    }
    Ok(encoded)
}

/// Encode any DPI the formula can represent: multiple of 50 in 50..=12800.
///
/// Values outside 400..=4050 are extrapolated (GUESSED): the formula was only
/// observed for confirmed range. Use only behind an explicit experimental flag.
pub fn encode_dpi_unverified(dpi: u32) -> Result<u16, DpiError> {
    if dpi % DPI_STEP != 0 {
        return Err(DpiError::NotMultipleOf50(dpi));
    }
    if !(DPI_FORMULA_MIN..=DPI_FORMULA_MAX).contains(&dpi) {
        return Err(DpiError::OutOfRange(dpi));
    }
    let k = dpi / DPI_STEP - 1;
    Ok((k as u16) | ((k as u16) << 8))
}

/// Decode an encoded DPI u16. Returns `None` unless both bytes are equal
/// (`encoded == 0x0101 * k`), then `DPI = 50 * (k + 1)`.
pub fn decode_dpi(encoded: u16) -> Option<u32> {
    let [lo, hi] = encoded.to_le_bytes();
    if lo != hi {
        return None;
    }
    Some(DPI_STEP * (lo as u32 + 1))
}

/// Decoded view of one 9-byte DPI preset record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preset {
    /// Raw enable byte: `0x01` = enabled, `0x00` = disabled in captures.
    pub enabled_raw: u8,
    /// Raw first u16 (the encoded DPI field, `StageDPIX` in the app JSON).
    pub dpi_encoded: u16,
    /// Decoded UI DPI when the encoding is valid, otherwise `None`.
    pub dpi: Option<u32>,
    /// Raw second u16 (`StageDPIY` in the app JSON). Shown as a plain LE number
    /// in the launch capture (400/800/1600/3200/6400); true meaning UNKNOWN.
    pub second_raw: u16,
    /// LED colour bytes R, G, B (fixed per preset in the original UI).
    pub rgb: [u8; 3],
}

impl Preset {
    /// True only for the captured enabled code `0x01`.
    pub fn is_enabled(&self) -> bool {
        self.enabled_raw == 0x01
    }
}

/// The 86-byte settings block with read-modify-write field accessors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsBlock {
    bytes: [u8; SETTINGS_LEN],
}

impl SettingsBlock {
    pub fn from_bytes(bytes: [u8; SETTINGS_LEN]) -> Self {
        Self { bytes }
    }

    pub fn as_bytes(&self) -> &[u8; SETTINGS_LEN] {
        &self.bytes
    }

    /// Bytes to send with `op06` for read-modify-write of this block.
    ///
    /// Every byte is copied verbatim except bytes 61, 62, 70 and 71, which
    /// are set to `0x03`. All 20 captured app writes carried `03 03` at those
    /// offsets while the launch read returned `00 00`; the reason is UNKNOWN.
    /// This matches the captured write template. Read back after writing.
    pub fn write_bytes(&self) -> [u8; SETTINGS_LEN] {
        let mut out = self.bytes;
        for off in WRITE_TEMPLATE_OFFSETS {
            out[off] = WRITE_TEMPLATE_BYTE;
        }
        out
    }

    /// Raw polling byte (offset 11).
    pub fn polling_raw(&self) -> u8 {
        self.bytes[POLLING_OFFSET]
    }

    /// Decoded polling rate, or `None` for a code never seen on the wire.
    pub fn polling(&self) -> Option<PollingRate> {
        PollingRate::from_code(self.bytes[POLLING_OFFSET])
    }

    /// Set the polling rate (byte 11 only).
    pub fn set_polling(&mut self, rate: PollingRate) {
        self.bytes[POLLING_OFFSET] = rate.code();
    }

    /// Raw active-preset byte (offset 12), 0-based.
    pub fn active_preset_index(&self) -> u8 {
        self.bytes[ACTIVE_PRESET_OFFSET]
    }

    /// Set the active preset index, 0..=4 (byte 12 only).
    pub fn set_active_preset(&mut self, index: u8) -> Result<(), SettingsError> {
        if index as usize >= PRESET_COUNT {
            return Err(SettingsError::InvalidActivePreset(index));
        }
        self.bytes[ACTIVE_PRESET_OFFSET] = index;
        Ok(())
    }

    fn record_offset(index: usize) -> Result<usize, SettingsError> {
        if index >= PRESET_COUNT {
            return Err(SettingsError::InvalidPresetIndex(index));
        }
        Ok(PRESET_BASE + PRESET_RECORD_LEN * index)
    }

    /// Decode preset record `index` (0 = Dpi1 .. 4 = Dpi5).
    pub fn preset(&self, index: usize) -> Result<Preset, SettingsError> {
        let base = Self::record_offset(index)?;
        let dpi_encoded = u16::from_le_bytes([self.bytes[base + REL_DPI], self.bytes[base + REL_DPI + 1]]);
        let second_raw = u16::from_le_bytes([self.bytes[base + REL_SECOND], self.bytes[base + REL_SECOND + 1]]);
        Ok(Preset {
            enabled_raw: self.bytes[base + REL_ENABLED],
            dpi_encoded,
            dpi: decode_dpi(dpi_encoded),
            second_raw,
            rgb: [
                self.bytes[base + REL_RGB],
                self.bytes[base + REL_RGB + 1],
                self.bytes[base + REL_RGB + 2],
            ],
        })
    }

    /// Enable or disable preset `index` (writes only its enable byte).
    pub fn set_preset_enabled(&mut self, index: usize, enabled: bool) -> Result<(), SettingsError> {
        let base = Self::record_offset(index)?;
        self.bytes[base + REL_ENABLED] = if enabled { 0x01 } else { 0x00 };
        Ok(())
    }

    /// Set preset `index` DPI to a wire-confirmed value (multiple of 50 in
    /// 400..=4050). Writes only the first u16 of the record; the second u16 is
    /// preserved unchanged.
    pub fn set_preset_dpi(&mut self, index: usize, dpi: u32) -> Result<(), SettingsError> {
        let base = Self::record_offset(index)?;
        let encoded = encode_dpi(dpi)?;
        self.write_dpi_encoded(base, encoded);
        Ok(())
    }

    /// Experimental: like [`set_preset_dpi`](Self::set_preset_dpi) but also
    /// accepts multiples of 50 outside 400..=4050 (formula extrapolation,
    /// GUESSED). Still rejects non-multiples of 50 and out-of-range values.
    pub fn set_preset_dpi_unverified(&mut self, index: usize, dpi: u32) -> Result<(), SettingsError> {
        let base = Self::record_offset(index)?;
        let encoded = encode_dpi_unverified(dpi)?;
        self.write_dpi_encoded(base, encoded);
        Ok(())
    }

    fn write_dpi_encoded(&mut self, base: usize, encoded: u16) {
        self.bytes[base + REL_DPI..base + REL_DPI + 2].copy_from_slice(&encoded.to_le_bytes());
    }

    /// Experimental: set the LED colour bytes of preset `index`.
    ///
    /// The block write opcode is confirmed, but the original UI only ever
    /// produced fixed per-preset colours, so writing custom RGB is GUESSED
    /// (PROTOCOL.md section 7). Preserve all other bytes.
    pub fn set_preset_rgb(&mut self, index: usize, rgb: [u8; 3]) -> Result<(), SettingsError> {
        let base = Self::record_offset(index)?;
        self.bytes[base + REL_RGB..base + REL_RGB + 3].copy_from_slice(&rgb);
        Ok(())
    }

    /// Raw debounce byte (offset 81).
    pub fn debounce_raw(&self) -> u8 {
        self.bytes[DEBOUNCE_OFFSET]
    }

    /// Decoded debounce time, or `None` for a code never seen on the wire.
    pub fn debounce(&self) -> Option<Debounce> {
        Debounce::from_code(self.bytes[DEBOUNCE_OFFSET])
    }

    /// Set the debounce time (byte 81 only).
    pub fn set_debounce(&mut self, debounce: Debounce) {
        self.bytes[DEBOUNCE_OFFSET] = debounce.code();
    }

    /// Raw sleep timeout in minutes: reads bytes 77..=80 directly for `field`.
    /// Values outside the option list are reported verbatim.
    pub fn sleep_minutes(&self, field: SleepField) -> u8 {
        self.bytes[field.offset()]
    }

    fn sleep_option(field: SleepField, minutes: u8) -> Result<SleepOption, SleepError> {
        sleep_options(field)
            .iter()
            .copied()
            .find(|option| option.minutes == minutes)
            .ok_or(SleepError::NotAnOption { field, minutes })
    }

    /// Set the sleep timeout for `field` to a captured option (only
    /// `field.offset()` is written). Listed but uncaptured options are refused
    /// with [`SleepError::NotCaptured`]; values outside the list with
    /// [`SleepError::NotAnOption`], leaving the block unchanged.
    pub fn set_sleep_minutes(&mut self, field: SleepField, minutes: u8) -> Result<(), SettingsError> {
        let option = Self::sleep_option(field, minutes)?;
        if !option.confirmed {
            return Err(SleepError::NotCaptured { field, minutes }.into());
        }
        self.bytes[field.offset()] = minutes;
        Ok(())
    }

    /// Experimental: like [`set_sleep_minutes`](Self::set_sleep_minutes) but
    /// also accepts uncaptured options from the original UI list (inferred
    /// direct-minute encoding). Still rejects values outside that list.
    pub fn set_sleep_minutes_unverified(&mut self, field: SleepField, minutes: u8) -> Result<(), SettingsError> {
        Self::sleep_option(field, minutes)?;
        self.bytes[field.offset()] = minutes;
        Ok(())
    }
}
