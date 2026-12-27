//! `op1A` battery/status reply decoding.
//!
//! Captured on wired PID `0x226E` and 2.4 GHz receiver PID `0x226F`
//! (`PROTOCOL.md` section 5.4). Reply data is two bytes at report bytes 8..9:
//! - byte 0: battery percentage, direct `0..=100` (`0x61` -> 97%);
//! - byte 1: power state (`0` not charging, `1` charging, `2` fully charged).

use std::fmt;

/// Charging/power state from reply data byte 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerState {
    /// `0`: on battery power, not charging (`power/powered.png`).
    NotCharging,
    /// `1`: charging (`power/powering.png`, lightning bolt).
    Charging,
    /// `2`: fully charged (`power/power.png`).
    FullyCharged,
}

impl PowerState {
    /// Decode the captured power-state codes; any other value is unknown.
    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::NotCharging),
            1 => Some(Self::Charging),
            2 => Some(Self::FullyCharged),
            _ => None,
        }
    }

    /// Wire code for this state.
    pub fn code(self) -> u8 {
        match self {
            Self::NotCharging => 0,
            Self::Charging => 1,
            Self::FullyCharged => 2,
        }
    }

    /// Short human-readable status matching the original app's power icon.
    pub fn label(self) -> &'static str {
        match self {
            Self::NotCharging => "not charging",
            Self::Charging => "charging",
            Self::FullyCharged => "fully charged",
        }
    }
}

impl fmt::Display for PowerState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Decoded `op1A` battery reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatteryReading {
    /// Battery percentage as reported (0..=100).
    pub percent: u8,
    /// Charging/power state.
    pub power: PowerState,
}

impl BatteryReading {
    /// Decode the 2-byte reply data (`reply[8..10]`).
    pub fn decode(data: &[u8]) -> Result<Self, BatteryDecodeError> {
        if data.len() < 2 {
            return Err(BatteryDecodeError::TooShort { actual: data.len() });
        }
        let percent = data[0];
        if percent > 100 {
            return Err(BatteryDecodeError::PercentOutOfRange { value: percent });
        }
        let power = PowerState::from_code(data[1]).ok_or(BatteryDecodeError::UnknownPowerState { code: data[1] })?;
        Ok(Self { percent, power })
    }
}

impl fmt::Display for BatteryReading {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}% ({})", self.percent, self.power.label())
    }
}

/// Errors from decoding an `op1A` battery reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatteryDecodeError {
    /// Reply data had fewer than 2 bytes.
    TooShort { actual: usize },
    /// Reply byte 0 was above 100.
    PercentOutOfRange { value: u8 },
    /// Reply byte 1 was not one of the captured states 0, 1 or 2.
    UnknownPowerState { code: u8 },
}

impl fmt::Display for BatteryDecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort { actual } => {
                write!(f, "battery reply too short: expected 2 data bytes, got {actual}")
            }
            Self::PercentOutOfRange { value } => {
                write!(f, "battery percentage {} out of range (expected 0..=100)", value)
            }
            Self::UnknownPowerState { code } => write!(
                f,
                "unknown battery power state 0x{code:02X} (expected 0, 1 or 2; capture the original app for this state)"
            ),
        }
    }
}

impl std::error::Error for BatteryDecodeError {}
