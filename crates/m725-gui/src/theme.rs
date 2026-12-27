#![allow(non_snake_case)]
//! Visual tokens and egui theme setup for `m725-gui` — brushed silver on
//! soft graphite: a deep neutral dark palette first, with a cool satin light
//! palette adapted to match.
//!
//! Two palettes share one token vocabulary:
//! - **Dark (default)**: charcoal ground (`#101113`), graphite secondary
//!   surfaces (`#181A1D`), elevated panels (`#202327`), soft silver-grey
//!   borders (`#34383D`), silver-white ink and a restrained brushed-silver
//!   accent (`#BFC4CC` / `#D4D8DE`).
//! - **Light**: cool porcelain ground, cool paper panels, layered graphite ink
//!   and the same brushed-silver action surfaces.
//!
//! Depth comes from surface lightness, thin borders and quiet ambient shadows.
//! A static grain overlay at very low alpha keeps large flats from looking
//! synthetic. Every colour pair that carries text or boundaries is checked for
//! contrast in both themes by `tests/theme.rs`.
//!
//! Type is deliberately limited to three sizes (24 / 14 / 12) and two weights:
//! Segoe UI Semibold for titles and labels, regular for running copy, plus a
//! true monospace face (Cascadia Mono / Consolas / DejaVu Sans Mono) for data
//! values, hex codes, section eyebrows and microcopy.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};

use egui::epaint::Shadow;
use egui::{
    pos2, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Id, Mesh,
    Painter, Rect, Shape, Stroke, TextureHandle, TextureOptions, Theme, ThemePreference, TextStyle,
};

// ---------------------------------------------------------------------------
// Palette definitions
// ---------------------------------------------------------------------------

/// Every theme-dependent colour and shadow token. The same fields exist for the
/// light and dark palettes, so screens never invent a theme-specific colour.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg_top: Color32,
    pub bg_bottom: Color32,
    pub bg: Color32,
    pub panel: Color32,
    pub sidebar: Color32,
    pub card: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub surface_active: Color32,
    pub surface_selected: Color32,
    pub code_bg: Color32,
    pub track_bg: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub highlight: Color32,
    pub text: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub text_disabled: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_ink: Color32,
    pub accent_fill: Color32,
    pub accent_fill_hover: Color32,
    pub accent_fill_active: Color32,
    pub on_accent: Color32,
    pub accent_soft: Color32,
    pub accent_border: Color32,
    /// Brushed-silver action surface gradient (top edge).
    pub metal_top: Color32,
    /// Brushed-silver action surface gradient (bottom edge).
    pub metal_bottom: Color32,
    pub metal_hover_top: Color32,
    pub metal_hover_bottom: Color32,
    pub metal_active_top: Color32,
    pub metal_active_bottom: Color32,
    pub metal_border: Color32,
    pub metal_hover_border: Color32,
    pub metal_active_border: Color32,
    /// Dark ink used on silver action surfaces.
    pub metal_ink: Color32,
    pub success: Color32,
    pub success_soft: Color32,
    pub warning: Color32,
    pub warning_soft: Color32,
    pub error: Color32,
    pub error_soft: Color32,
    pub steel: Color32,
    pub steel_soft: Color32,
    pub grain_tint: Color32,
    pub shadow_card: Shadow,
    pub shadow_raised: Shadow,
    pub shadow_button: Shadow,
    pub shadow_primary: Shadow,
    pub shadow_mark: Shadow,
    pub shadow_modal: Shadow,
    pub shadow_overlay: Shadow,
    /// Peak opacity of the modal backdrop (0–255), scaled by the entrance fade.
    pub backdrop_alpha: u8,
}

/// Brushed-silver action ramp shared by both themes: a quiet two-stop metal
/// that reads as satin aluminium rather than chrome.
const RAW_METAL_TOP: Color32 = Color32::from_rgb(0xD4, 0xD8, 0xDE);
const RAW_METAL_BOTTOM: Color32 = Color32::from_rgb(0xBF, 0xC4, 0xCC);
const RAW_METAL_HOVER_TOP: Color32 = Color32::from_rgb(0xDE, 0xE1, 0xE6);
const RAW_METAL_HOVER_BOTTOM: Color32 = Color32::from_rgb(0xCD, 0xD2, 0xD9);
const RAW_METAL_ACTIVE_TOP: Color32 = Color32::from_rgb(0xC6, 0xCB, 0xD2);
const RAW_METAL_ACTIVE_BOTTOM: Color32 = Color32::from_rgb(0xA9, 0xAF, 0xB8);
const RAW_METAL_BORDER: Color32 = Color32::from_rgb(0x7A, 0x81, 0x8D);
const RAW_METAL_HOVER_BORDER: Color32 = Color32::from_rgb(0xB3, 0xB9, 0xC2);
const RAW_METAL_ACTIVE_BORDER: Color32 = Color32::from_rgb(0x6B, 0x72, 0x7E);
const RAW_METAL_INK: Color32 = Color32::from_rgb(0x14, 0x15, 0x18);

/// Cool satin light palette — porcelain ground, crisp paper panels, graphite
/// ink and the same brushed-silver action surfaces.
pub const LIGHT: Palette = Palette {
    bg_top: Color32::from_rgb(0xF4, 0xF5, 0xF7),
    bg_bottom: Color32::from_rgb(0xE6, 0xE8, 0xEC),
    bg: Color32::from_rgb(0xED, 0xEF, 0xF2),
    panel: Color32::from_rgb(0xF2, 0xF3, 0xF6),
    sidebar: Color32::from_rgb(0xF2, 0xF3, 0xF6),
    card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    surface: Color32::from_rgb(0xEC, 0xEE, 0xF1),
    surface_hover: Color32::from_rgb(0xE3, 0xE6, 0xEA),
    surface_active: Color32::from_rgb(0xD8, 0xDC, 0xE2),
    surface_selected: Color32::from_rgb(0xDD, 0xE2, 0xE8),
    code_bg: Color32::from_rgb(0xE9, 0xEB, 0xEF),
    track_bg: Color32::from_rgb(0xD2, 0xD6, 0xDC),
    border: Color32::from_rgb(0xCD, 0xD1, 0xD8),
    border_strong: Color32::from_rgb(0x6B, 0x72, 0x7D),
    // 1px top edge highlight: white at 92% opacity.
    highlight: Color32::from_rgba_unmultiplied_const(255, 255, 255, 235),
    text: Color32::from_rgb(0x18, 0x1A, 0x1D),
    text_secondary: Color32::from_rgb(0x4D, 0x53, 0x5C),
    text_muted: Color32::from_rgb(0x55, 0x5C, 0x66),
    text_disabled: Color32::from_rgb(0x73, 0x7A, 0x86),
    accent: Color32::from_rgb(0x5C, 0x64, 0x70),
    accent_hover: Color32::from_rgb(0x4A, 0x52, 0x5D),
    accent_ink: Color32::from_rgb(0x3F, 0x46, 0x50),
    accent_fill: RAW_METAL_BOTTOM,
    accent_fill_hover: RAW_METAL_HOVER_BOTTOM,
    accent_fill_active: RAW_METAL_ACTIVE_BOTTOM,
    on_accent: RAW_METAL_INK,
    accent_soft: Color32::from_rgb(0xDD, 0xE2, 0xE8),
    accent_border: Color32::from_rgb(0x9A, 0xA1, 0xAC),
    metal_top: RAW_METAL_TOP,
    metal_bottom: RAW_METAL_BOTTOM,
    metal_hover_top: RAW_METAL_HOVER_TOP,
    metal_hover_bottom: RAW_METAL_HOVER_BOTTOM,
    metal_active_top: RAW_METAL_ACTIVE_TOP,
    metal_active_bottom: RAW_METAL_ACTIVE_BOTTOM,
    metal_border: RAW_METAL_BORDER,
    metal_hover_border: RAW_METAL_HOVER_BORDER,
    metal_active_border: RAW_METAL_ACTIVE_BORDER,
    metal_ink: RAW_METAL_INK,
    success: Color32::from_rgb(0x2C, 0x6B, 0x4A),
    success_soft: Color32::from_rgb(0xE0, 0xEF, 0xE6),
    warning: Color32::from_rgb(0x7B, 0x58, 0x17),
    warning_soft: Color32::from_rgb(0xF5, 0xEB, 0xD5),
    error: Color32::from_rgb(0xA2, 0x3E, 0x33),
    error_soft: Color32::from_rgb(0xF7, 0xE3, 0xE0),
    steel: Color32::from_rgb(0x2F, 0x61, 0x78),
    steel_soft: Color32::from_rgb(0xDF, 0xEA, 0xF0),
    // Barely-there dark grain; about 2% peak.
    grain_tint: Color32::from_rgba_unmultiplied_const(0, 0, 0, 7),
    shadow_card: Shadow {
        offset: [0, 2],
        blur: 8,
        spread: 0,
        color: Color32::from_black_alpha(12),
    },
    shadow_raised: Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(18),
    },
    shadow_button: Shadow {
        offset: [0, 1],
        blur: 3,
        spread: 0,
        color: Color32::from_black_alpha(10),
    },
    shadow_primary: Shadow {
        offset: [0, 2],
        blur: 6,
        spread: 0,
        color: Color32::from_black_alpha(16),
    },
    shadow_mark: Shadow {
        offset: [0, 2],
        blur: 6,
        spread: 0,
        color: Color32::from_black_alpha(16),
    },
    shadow_modal: Shadow {
        offset: [0, 16],
        blur: 40,
        spread: 0,
        color: Color32::from_black_alpha(120),
    },
    shadow_overlay: Shadow {
        offset: [0, 8],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(90),
    },
    backdrop_alpha: 125,
};

/// Brushed-graphite dark palette — deep charcoal ground, layered graphite
/// surfaces, soft silver-grey borders, silver-white ink and restrained
/// brushed-silver accents. This is the app's default appearance.
pub const DARK: Palette = Palette {
    bg_top: Color32::from_rgb(0x13, 0x15, 0x18),
    bg_bottom: Color32::from_rgb(0x0D, 0x0E, 0x10),
    bg: Color32::from_rgb(0x10, 0x11, 0x13),
    panel: Color32::from_rgb(0x18, 0x1A, 0x1D),
    sidebar: Color32::from_rgb(0x18, 0x1A, 0x1D),
    card: Color32::from_rgb(0x20, 0x23, 0x27),
    surface: Color32::from_rgb(0x1B, 0x1D, 0x21),
    surface_hover: Color32::from_rgb(0x28, 0x2B, 0x30),
    surface_active: Color32::from_rgb(0x14, 0x16, 0x19),
    surface_selected: Color32::from_rgb(0x22, 0x27, 0x2D),
    code_bg: Color32::from_rgb(0x14, 0x16, 0x19),
    track_bg: Color32::from_rgb(0x14, 0x16, 0x19),
    border: Color32::from_rgb(0x34, 0x38, 0x3D),
    border_strong: Color32::from_rgb(0x7A, 0x81, 0x8C),
    // 1px top edge highlight: white at 8% opacity.
    highlight: Color32::from_rgba_unmultiplied_const(255, 255, 255, 20),
    text: Color32::from_rgb(0xE5, 0xE7, 0xEB),
    text_secondary: Color32::from_rgb(0x92, 0x97, 0x9F),
    text_muted: Color32::from_rgb(0x8C, 0x92, 0x9B),
    text_disabled: Color32::from_rgb(0x6B, 0x72, 0x7C),
    accent: Color32::from_rgb(0xBF, 0xC4, 0xCC),
    accent_hover: Color32::from_rgb(0xD4, 0xD8, 0xDE),
    accent_ink: Color32::from_rgb(0xD4, 0xD8, 0xDE),
    accent_fill: RAW_METAL_BOTTOM,
    accent_fill_hover: RAW_METAL_HOVER_BOTTOM,
    accent_fill_active: RAW_METAL_ACTIVE_BOTTOM,
    on_accent: RAW_METAL_INK,
    accent_soft: Color32::from_rgb(0x24, 0x29, 0x30),
    accent_border: Color32::from_rgb(0x7E, 0x85, 0x90),
    metal_top: RAW_METAL_TOP,
    metal_bottom: RAW_METAL_BOTTOM,
    metal_hover_top: RAW_METAL_HOVER_TOP,
    metal_hover_bottom: RAW_METAL_HOVER_BOTTOM,
    metal_active_top: RAW_METAL_ACTIVE_TOP,
    metal_active_bottom: RAW_METAL_ACTIVE_BOTTOM,
    metal_border: RAW_METAL_BORDER,
    metal_hover_border: RAW_METAL_HOVER_BORDER,
    metal_active_border: RAW_METAL_ACTIVE_BORDER,
    metal_ink: RAW_METAL_INK,
    success: Color32::from_rgb(0x8F, 0xD0, 0xAC),
    success_soft: Color32::from_rgb(0x1A, 0x2A, 0x22),
    warning: Color32::from_rgb(0xDC, 0xB3, 0x6C),
    warning_soft: Color32::from_rgb(0x2D, 0x26, 0x18),
    error: Color32::from_rgb(0xE7, 0x9A, 0x93),
    error_soft: Color32::from_rgb(0x33, 0x1E, 0x1E),
    steel: Color32::from_rgb(0x91, 0xBE, 0xD3),
    steel_soft: Color32::from_rgb(0x1A, 0x2A, 0x32),
    // Barely-there light grain; about 3% peak.
    grain_tint: Color32::from_rgba_unmultiplied_const(255, 255, 255, 8),
    shadow_card: Shadow {
        offset: [0, 4],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(58),
    },
    shadow_raised: Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(78),
    },
    shadow_button: Shadow {
        offset: [0, 2],
        blur: 4,
        spread: 0,
        color: Color32::from_black_alpha(44),
    },
    shadow_primary: Shadow {
        offset: [0, 2],
        blur: 6,
        spread: 0,
        color: Color32::from_black_alpha(54),
    },
    shadow_mark: Shadow {
        offset: [0, 2],
        blur: 6,
        spread: 0,
        color: Color32::from_black_alpha(44),
    },
    shadow_modal: Shadow {
        offset: [0, 20],
        blur: 48,
        spread: 0,
        color: Color32::from_black_alpha(180),
    },
    shadow_overlay: Shadow {
        offset: [0, 8],
        blur: 20,
        spread: 0,
        color: Color32::from_black_alpha(140),
    },
    backdrop_alpha: 170,
};

const LIGHT_INDEX: u8 = 0;
const DARK_INDEX: u8 = 1;
static ACTIVE: AtomicU8 = AtomicU8::new(LIGHT_INDEX);

/// The palette currently painted by the UI. Cheap: one relaxed atomic load.
#[inline]
pub fn active() -> &'static Palette {
    if ACTIVE.load(Ordering::Relaxed) == DARK_INDEX {
        &DARK
    } else {
        &LIGHT
    }
}

/// True while the dark palette is active. Widgets use this only for small
/// contrast fixes that no single token can express (e.g. a knob outline).
#[inline]
pub fn is_dark() -> bool {
    ACTIVE.load(Ordering::Relaxed) == DARK_INDEX
}

fn set_active(theme: Theme) {
    ACTIVE.store(
        match theme {
            Theme::Dark => DARK_INDEX,
            Theme::Light => LIGHT_INDEX,
        },
        Ordering::Relaxed,
    );
}

// ---------------------------------------------------------------------------
// Live token accessors
// ---------------------------------------------------------------------------
//
// Screens call these functions (e.g. `TEXT()`, `CARD()`) instead of reading a
// compile-time constant, so switching the theme re-skins every widget without
// restarting. They keep SCREAMING_CASE names to stay visually distinct from
// ordinary function calls.

macro_rules! token {
    ($($name:ident => $field:ident),* $(,)?) => {
        $(
            #[doc = concat!("Active palette token `", stringify!($field), "`.")]
            #[inline]
            pub fn $name() -> Color32 {
                active().$field
            }
        )*
    };
}

macro_rules! shadow_token {
    ($($name:ident => $field:ident),* $(,)?) => {
        $(
            #[doc = concat!("Active palette shadow `", stringify!($field), "`.")]
            #[inline]
            pub fn $name() -> Shadow {
                active().$field
            }
        )*
    };
}

token! {
    BG_TOP => bg_top,
    BG_BOTTOM => bg_bottom,
    BG => bg,
    PANEL => panel,
    SIDEBAR => sidebar,
    CARD => card,
    SURFACE => surface,
    SURFACE_HOVER => surface_hover,
    SURFACE_ACTIVE => surface_active,
    SURFACE_SELECTED => surface_selected,
    CODE_BG => code_bg,
    TRACK_BG => track_bg,
    BORDER => border,
    BORDER_STRONG => border_strong,
    HIGHLIGHT => highlight,
    TEXT => text,
    TEXT_SECONDARY => text_secondary,
    TEXT_MUTED => text_muted,
    TEXT_DISABLED => text_disabled,
    ACCENT => accent,
    ACCENT_HOVER => accent_hover,
    ACCENT_INK => accent_ink,
    ACCENT_FILL => accent_fill,
    ACCENT_FILL_HOVER => accent_fill_hover,
    ACCENT_FILL_ACTIVE => accent_fill_active,
    ON_ACCENT => on_accent,
    ACCENT_SOFT => accent_soft,
    ACCENT_BORDER => accent_border,
    METAL_TOP => metal_top,
    METAL_BOTTOM => metal_bottom,
    METAL_HOVER_TOP => metal_hover_top,
    METAL_HOVER_BOTTOM => metal_hover_bottom,
    METAL_ACTIVE_TOP => metal_active_top,
    METAL_ACTIVE_BOTTOM => metal_active_bottom,
    METAL_BORDER => metal_border,
    METAL_HOVER_BORDER => metal_hover_border,
    METAL_ACTIVE_BORDER => metal_active_border,
    METAL_INK => metal_ink,
    SUCCESS => success,
    SUCCESS_SOFT => success_soft,
    WARNING => warning,
    WARNING_SOFT => warning_soft,
    ERROR => error,
    ERROR_SOFT => error_soft,
    STEEL => steel,
    STEEL_SOFT => steel_soft,
    GRAIN_TINT => grain_tint,
}

shadow_token! {
    SHADOW_CARD => shadow_card,
    SHADOW_RAISED => shadow_raised,
    SHADOW_BUTTON => shadow_button,
    SHADOW_PRIMARY => shadow_primary,
    SHADOW_MARK => shadow_mark,
    SHADOW_MODAL => shadow_modal,
    SHADOW_OVERLAY => shadow_overlay,
}

/// Universal white/black used only for blending helpers, never as a theme tone.
pub const WHITE: Color32 = Color32::from_rgb(255, 255, 255);
pub const BLACK: Color32 = Color32::from_rgb(0, 0, 0);

/// Modal backdrop colour at `t` of its entrance (`0.0..=1.0`).
pub fn backdrop(t: f32) -> Color32 {
    let alpha = (f32::from(active().backdrop_alpha) * t.clamp(0.0, 1.0)).round() as u8;
    Color32::from_black_alpha(alpha)
}

// ---------------------------------------------------------------------------
// Spacing, radii, motion
// ---------------------------------------------------------------------------

/// The only spacing steps used for margins, padding, gaps and stack rhythm:
/// 4 / 8 / 12 / 16 / 24 / 32 px.
pub const SPACE_1: f32 = 4.0;
pub const SPACE_2: f32 = 8.0;
pub const SPACE_3: f32 = 12.0;
pub const SPACE_4: f32 = 16.0;
pub const SPACE_6: f32 = 24.0;
pub const SPACE_8: f32 = 32.0;

/// One control height for every button, input, dropdown, color well and
/// segmented switch (8px grid).
pub const CONTROL_HEIGHT: f32 = 40.0;
/// Height of menu options inside combo-box popups (4px grid).
pub const MENU_ROW_HEIGHT: f32 = 32.0;
/// Equal inner padding for cards and panels (8px grid).
pub const CARD_PADDING: i8 = 16;

/// Three text sizes, nothing else.
pub const TYPE_TITLE: f32 = 24.0;
pub const TYPE_BODY: f32 = 14.0;
pub const TYPE_CAPTION: f32 = 12.0;

/// Small control radius (wells, chips, icon tiles).
pub const RADIUS_SM: u8 = 8;
/// Floating strip, callout and popup radius.
pub const RADIUS_MD: u8 = 10;
/// Modal sheet and hero card radius.
pub const RADIUS_LG: u8 = 16;
/// Raised cards and stage stations.
pub const RADIUS_CARD: u8 = 12;
/// Buttons, inputs, dropdowns and segmented controls.
pub const RADIUS_BUTTON: u8 = 10;
/// Chips and stamps.
pub const RADIUS_CHIP: u8 = 8;

/// Width of the left sidebar.
pub const SIDEBAR_WIDTH: f32 = 256.0;

/// Soft ease-out motion, 150–200 ms. Nothing bounces or loops.
pub const MOTION_FAST: f32 = 0.15;
pub const MOTION_BASE: f32 = 0.18;
pub const MOTION_SLOW: f32 = 0.20;

// ---------------------------------------------------------------------------
// Colour helpers
// ---------------------------------------------------------------------------

fn lerp_channel(a: u8, b: u8, t: f32) -> u8 {
    let a = f32::from(a);
    let b = f32::from(b);
    (a + (b - a) * t).round().clamp(0.0, 255.0) as u8
}

/// Linear blend between two opaque colours, clamped to `0.0..=1.0`.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    Color32::from_rgb(
        lerp_channel(a.r(), b.r(), t),
        lerp_channel(a.g(), b.g(), t),
        lerp_channel(a.b(), b.b(), t),
    )
}

// ---------------------------------------------------------------------------
// WCAG contrast helpers (pure, unit-tested)
// ---------------------------------------------------------------------------

fn channel_linear(byte: u8) -> f32 {
    let c = f32::from(byte) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn relative_luminance(color: Color32) -> f32 {
    0.2126 * channel_linear(color.r())
        + 0.7152 * channel_linear(color.g())
        + 0.0722 * channel_linear(color.b())
}

/// WCAG 2.x contrast ratio between two opaque colours, from 1.0 to 21.0.
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (lighter, darker) = if la >= lb { (la, lb) } else { (lb, la) };
    (lighter + 0.05) / (darker + 0.05)
}

// ---------------------------------------------------------------------------
// Theme preference and persistence
// ---------------------------------------------------------------------------

/// User-facing appearance setting. Default is `Dark`; `Light` and `System`
/// remain available from the sidebar switch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ThemeMode {
    Light,
    #[default]
    Dark,
    System,
}

impl ThemeMode {
    /// Segments shown in the appearance switch, left to right.
    pub const ALL: [ThemeMode; 3] = [ThemeMode::Light, ThemeMode::Dark, ThemeMode::System];

    /// Short label for the segmented control.
    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Light => "Light",
            ThemeMode::Dark => "Dark",
            ThemeMode::System => "System",
        }
    }

    /// Stable lowercase form written to the settings file.
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
            ThemeMode::System => "system",
        }
    }

    /// Parse a stored or environment value; unknown text is ignored.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "light" => Some(ThemeMode::Light),
            "dark" => Some(ThemeMode::Dark),
            "system" => Some(ThemeMode::System),
            _ => None,
        }
    }

    /// egui's preference for this mode (`System` follows the OS).
    pub fn preference(self) -> ThemePreference {
        match self {
            ThemeMode::Light => ThemePreference::Light,
            ThemeMode::Dark => ThemePreference::Dark,
            ThemeMode::System => ThemePreference::System,
        }
    }
}

/// File name of the per-user UI settings file (theme choice lives here).
pub const SETTINGS_FILE: &str = "ui-settings.txt";

/// Path of `ui-settings.txt`: `M725_GUI_DATA_DIR` for demo/visual runs, else
/// the same per-user data folder as backups and profiles.
pub fn settings_path() -> PathBuf {
    let dir = match std::env::var_os("M725_GUI_DATA_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => crate::backup_store::data_dir(),
    };
    dir.join(SETTINGS_FILE)
}

/// Parse the settings file text. Missing, empty, or unknown values fall back
/// to `Dark`.
pub fn parse_settings(text: &str) -> ThemeMode {
    let mut mode = ThemeMode::Dark;
    for line in text.lines() {
        let line = line.trim();
        if let Some(value) = line.strip_prefix("theme=") {
            if let Some(parsed) = ThemeMode::parse(value) {
                mode = parsed;
            }
        }
    }
    mode
}

/// Encode the settings file text.
pub fn encode_settings(mode: ThemeMode) -> String {
    format!("theme={}\n", mode.as_str())
}

/// Read the remembered theme from a specific path; errors mean `Dark`.
pub fn load_mode_from(path: &Path) -> ThemeMode {
    std::fs::read_to_string(path)
        .map(|text| parse_settings(&text))
        .unwrap_or(ThemeMode::Dark)
}

/// Remember `mode` at a specific path.
pub fn save_mode_to(path: &Path, mode: ThemeMode) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, encode_settings(mode))
}

/// Remembered theme from the per-user settings file.
pub fn load_mode() -> ThemeMode {
    load_mode_from(&settings_path())
}

/// Persist the chosen theme so the next launch keeps it.
pub fn save_mode(mode: ThemeMode) -> std::io::Result<()> {
    save_mode_to(&settings_path(), mode)
}

// ---------------------------------------------------------------------------
// Static grain texture
// ---------------------------------------------------------------------------

/// Side length of the tileable grain texture, in texels / logical points.
pub const GRAIN_TILE: usize = 128;
const GRAIN_KEY: &str = "m725-silver-grain";

fn grain_hash(x: usize, y: usize) -> u32 {
    let mut h = (x as u32)
        .wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA6B)
        ^ 0xA5A5_5A5A;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    h
}

/// Deterministic monochrome noise tile. The same bytes are produced on every
/// call, and the texture repeats seamlessly because the noise is generated
/// per pixel with no edge-dependent filter.
pub fn grain_pixels() -> Vec<Color32> {
    let mut pixels = Vec::with_capacity(GRAIN_TILE * GRAIN_TILE);
    for y in 0..GRAIN_TILE {
        for x in 0..GRAIN_TILE {
            let h = grain_hash(x, y);
            // Mid-heavy grayscale noise: specks range from charcoal to chalk.
            let v = 48 + ((h >> 8) & 0xFF) * 176 / 255;
            let v = v as u8;
            pixels.push(Color32::from_rgb(v, v, v));
        }
    }
    pixels
}

fn grain_id() -> Id {
    Id::unique(GRAIN_KEY)
}

fn install_grain(ctx: &Context) {
    let image = egui::ColorImage::new([GRAIN_TILE, GRAIN_TILE], grain_pixels());
    let handle = ctx.load_texture(GRAIN_KEY, image, TextureOptions::LINEAR_REPEAT);
    ctx.data_mut(|data| data.insert_temp(grain_id(), handle));
}

fn grain_texture(ctx: &Context) -> Option<TextureHandle> {
    ctx.data(|data| data.get_temp::<TextureHandle>(grain_id()))
}

/// Paint the static grain overlay across `rect`, mapped in window coordinates
/// so it stays put while content scrolls. Call before text and icons are drawn.
/// The tint is deliberately faint (about 3% peak in Dark, 2% in Light) so it
/// reads as material tooth rather than visible noise.
pub fn paint_grain(painter: &Painter, rect: Rect, ctx: &Context) {
    if GRAIN_TINT().a() == 0 {
        return;
    }
    let Some(texture) = grain_texture(ctx) else {
        return;
    };
    let tile = GRAIN_TILE as f32;
    let uv = Rect::from_min_max(
        pos2(rect.left() / tile, rect.top() / tile),
        pos2(rect.right() / tile, rect.bottom() / tile),
    );
    painter.image(texture.id(), rect, uv, GRAIN_TINT());
}

/// Paint the full soft vertical page gradient with grain on top. Draw behind
/// every panel (call on the background layer). Three stops keep the dark
/// gradient even across its short range.
pub fn paint_page_background(painter: &Painter, rect: Rect, ctx: &Context) {
    let mut mesh = Mesh::default();
    let top = BG_TOP();
    let mid = BG();
    let bottom = BG_BOTTOM();
    let mid_y = rect.center().y;
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(pos2(rect.right(), mid_y), mid);
    mesh.colored_vertex(pos2(rect.left(), mid_y), mid);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    mesh.add_triangle(3, 2, 4);
    mesh.add_triangle(3, 4, 5);
    painter.add(Shape::mesh(mesh));
    paint_grain(painter, rect, ctx);
}

// ---------------------------------------------------------------------------
// Fonts: two weights (semibold + regular) and a true monospace
// ---------------------------------------------------------------------------

const STRONG_KEY: &str = "m725-semibold";
const REGULAR_KEY: &str = "m725-regular";
const MONO_KEY: &str = "m725-mono";

fn regular_candidates() -> Vec<&'static str> {
    vec![
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\SegUIVar.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    ]
}

fn semibold_candidates() -> Vec<&'static str> {
    vec![
        "C:\\Windows\\Fonts\\seguisb.ttf",
        "C:\\Windows\\Fonts\\segoeuib.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    ]
}

fn mono_candidates() -> Vec<&'static str> {
    vec![
        "C:\\Windows\\Fonts\\CascadiaMono.ttf",
        "C:\\Windows\\Fonts\\consola.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationMono-Regular.ttf",
        "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
    ]
}

fn first_readable(candidates: &[&'static str]) -> Option<Vec<u8>> {
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            // Reject empty or non-font files early; egui will otherwise fail at
            // atlas build time.
            if bytes.len() > 1024 {
                return Some(bytes);
            }
        }
    }
    None
}

fn insert_face(fonts: &mut FontDefinitions, key: &str, bytes: Option<Vec<u8>>) -> Option<String> {
    let bytes = bytes?;
    fonts
        .font_data
        .insert(key.to_owned(), std::sync::Arc::new(FontData::from_owned(bytes)));
    Some(key.to_owned())
}

fn add_family(
    fonts: &mut FontDefinitions,
    family: FontFamily,
    face: Option<String>,
    fallback: &[String],
) {
    let mut chain = Vec::new();
    if let Some(face) = face {
        chain.push(face);
    }
    chain.extend(fallback.iter().cloned());
    fonts.families.insert(family, chain);
}

/// Install the semibold, regular and mono faces if present, keeping egui
/// defaults as fallback for missing glyphs. If no mono face is readable,
/// Monospace falls back to the regular sans so data rows stay legible.
pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();

    let regular = insert_face(&mut fonts, REGULAR_KEY, first_readable(&regular_candidates()));
    let semibold = insert_face(&mut fonts, STRONG_KEY, first_readable(&semibold_candidates()));
    let mono = insert_face(&mut fonts, MONO_KEY, first_readable(&mono_candidates()));

    if let Some(face) = regular.clone() {
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, face.clone());
        if let Some(mono_face) = mono {
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, mono_face);
        } else {
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push(face);
        }
    }

    let proportional_fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    add_family(
        &mut fonts,
        FontFamily::Name(STRONG_KEY.into()),
        semibold,
        &proportional_fallback,
    );

    ctx.set_fonts(fonts);
}

/// Semibold face for titles, headings, labels, buttons and values — one of
/// only two weights in the UI.
pub fn display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(STRONG_KEY.into()))
}

/// Semibold face for labels and button captions.
pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(STRONG_KEY.into()))
}

/// Regular face for running copy.
pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// True monospace face for data values, hex codes, paths and microcopy.
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

// ---------------------------------------------------------------------------
// egui theme
// ---------------------------------------------------------------------------

fn widget_visuals(fill: Color32, stroke: Color32, fg: Color32) -> egui::style::WidgetVisuals {
    egui::style::WidgetVisuals {
        bg_fill: fill,
        weak_bg_fill: fill,
        bg_stroke: Stroke::new(1.0, stroke),
        corner_radius: CornerRadius::same(RADIUS_BUTTON),
        fg_stroke: Stroke::new(1.0, fg),
        expansion: 0.0,
    }
}

fn base_styles(ctx: &Context) {
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(SPACE_2, SPACE_2);
        style.spacing.button_padding = egui::vec2(SPACE_3, SPACE_2);
        style.spacing.window_margin = egui::Margin::same(SPACE_4 as i8);
        style.spacing.menu_margin = egui::Margin::same(SPACE_2 as i8);
        style.spacing.interact_size = egui::vec2(CONTROL_HEIGHT, CONTROL_HEIGHT);
        style.spacing.combo_width = 160.0;
        style.spacing.indent = SPACE_4;
        style.spacing.slider_width = 180.0;
        style.spacing.icon_width = 16.0;
        style.spacing.icon_width_inner = 8.0;
        style.spacing.icon_spacing = SPACE_2;
        style.spacing.scroll.bar_width = 8.0;
        style.spacing.scroll.floating = true;
        style.spacing.scroll.foreground_color = true;
        style.spacing.scroll.bar_inner_margin = 4.0;
        style.spacing.scroll.bar_outer_margin = 4.0;
        style.spacing.scroll.handle_min_length = 32.0;

        style
            .text_styles
            .insert(TextStyle::Heading, display(TYPE_TITLE));
        style
            .text_styles
            .insert(TextStyle::Body, body(TYPE_BODY));
        style
            .text_styles
            .insert(TextStyle::Button, strong(TYPE_BODY));
        style
            .text_styles
            .insert(TextStyle::Small, body(TYPE_CAPTION));
        style
            .text_styles
            .insert(TextStyle::Monospace, mono(TYPE_CAPTION));
        style.animation_time = MOTION_BASE;
    });
}

fn apply_style_visuals(style: &mut egui::Style, theme: Theme) {
    let p = active();
    let mut visuals = match theme {
        Theme::Dark => egui::Visuals::dark(),
        Theme::Light => egui::Visuals::light(),
    };
    visuals.dark_mode = matches!(theme, Theme::Dark);
    visuals.override_text_color = Some(p.text);
    visuals.panel_fill = p.panel;
    visuals.window_fill = p.card;
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.window_corner_radius = CornerRadius::same(RADIUS_MD);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_MD);
    visuals.window_shadow = p.shadow_raised;
    visuals.popup_shadow = p.shadow_overlay;
    visuals.extreme_bg_color = p.code_bg;
    visuals.faint_bg_color = p.panel;
    visuals.code.bg_color = p.code_bg;
    visuals.code.stroke = Stroke::new(1.0, p.border);
    visuals.code.corner_radius = CornerRadius::same(RADIUS_SM);
    visuals.code.text_color = Some(p.text);
    visuals.hyperlink_color = p.accent_ink;
    visuals.warn_fg_color = p.warning;
    visuals.error_fg_color = p.error;
    visuals.selection.bg_fill = p.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0, p.accent_ink);
    visuals.disabled_alpha = 0.5;
    // Text edit backgrounds (search fields, inputs) sit in a recessed well.
    visuals.text_edit_bg_color = Some(p.code_bg);

    visuals.widgets.noninteractive = widget_visuals(p.panel, p.border, p.text_secondary);
    visuals.widgets.inactive = widget_visuals(p.card, p.border_strong, p.text);
    visuals.widgets.hovered = widget_visuals(p.surface_hover, p.accent, p.text);
    visuals.widgets.active = widget_visuals(p.surface_active, p.accent_ink, p.text);
    visuals.widgets.open = widget_visuals(p.card, p.accent, p.text);
    // Scrollbars paint their handle from the foreground stroke; keep them
    // quiet until hovered.
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text_muted);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, p.accent_ink);

    style.visuals = visuals;
}

/// One-time setup: fonts, grain texture, and spacing/typography for both
/// theme slots. Call once at startup before [`apply_mode`].
pub fn init(ctx: &Context) {
    install_fonts(ctx);
    install_grain(ctx);
    base_styles(ctx);
}

/// Make `theme` the active palette and refresh egui's own visuals. Both style
/// slots receive the same palette so popups and menus follow immediately.
pub fn apply_effective(ctx: &Context, theme: Theme) {
    set_active(theme);
    ctx.all_styles_mut(|style| apply_style_visuals(style, theme));
}

/// Apply a [`ThemeMode`] live: set egui's preference (following the OS for
/// `System`), resolve the effective theme, and install its palette. Returns the
/// effective theme so the caller can notice later OS theme changes.
pub fn apply_mode(ctx: &Context, mode: ThemeMode) -> Theme {
    ctx.set_theme(mode.preference());
    let effective = ctx.theme();
    apply_effective(ctx, effective);
    ctx.request_repaint();
    effective
}

/// Resolve the accent used for text or icons on a given ground. Kept tiny so
/// call sites do not invent their own variants.
pub fn accent_for(selected: bool) -> Color32 {
    if selected {
        ACCENT_INK()
    } else {
        TEXT_SECONDARY()
    }
}
