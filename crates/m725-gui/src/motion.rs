//! Soft, calm motion for the silver UI.
//!
//! Transitions are short ease-out fades or slides (150–200 ms) driven by
//! egui's own animation clock. Nothing bounces or overshoots. The only ambient
//! loop is the slow About developer halo ([`ambient_time`] / [`breathe`]),
//! which is frozen when reduced motion is requested. Callers draw the static
//! end state every frame and use the returned `0.0..=1.0` progress only to
//! shape the transition, so reduced-motion screenshots and late frames stay
//! legible.

use std::sync::OnceLock;
use std::time::Duration;

use egui::{Context, Id, Ui};

use crate::theme::{self, MOTION_BASE};

const AMBIENT_REPAINT_MS: u64 = 40;

/// Animate `false -> true` once for `id` and return the current `0.0..=1.0`
/// eased progress. A fresh id starts at zero, which makes it useful for page
/// and modal entrances. While a transition is in flight a repaint is scheduled
/// so the settle completes even if the pointer is idle.
pub fn enter(ctx: &Context, id: Id, duration: f32) -> f32 {
    if reduced() {
        return 1.0;
    }
    progress(ctx, id, true, duration)
}

/// Animate towards `on` for `id` and return the current eased `0.0..=1.0`
/// progress. Use this for hover, selection, toggle, and slider settles.
pub fn progress(ctx: &Context, id: Id, on: bool, duration: f32) -> f32 {
    if reduced() {
        return if on { 1.0 } else { 0.0 };
    }
    let t = ctx.animate_bool_with_time(id, on, duration.max(0.001));
    if t > 0.0 && t < 1.0 {
        ctx.request_repaint_after(Duration::from_millis(16));
    }
    ease_out(t)
}

/// Egui clock for a slow, page-scoped ambient loop. Returns `None` when reduced
/// motion is requested (or egui animations are disabled), so callers draw the
/// static resting frame. While active it schedules a calm 25 fps repaint.
pub fn ambient_time(ctx: &Context) -> Option<f64> {
    if reduced() || ctx.global_style().animation_time <= 0.0 {
        return None;
    }
    ctx.request_repaint_after(Duration::from_millis(AMBIENT_REPAINT_MS));
    Some(ctx.input(|i| i.time))
}

/// Slow cosine breath in `0.0..=1.0`: `0` at the phase boundary, `1` halfway
/// through the period. Used for low-alpha halos; it never overshoots.
pub fn breathe(time: f64, period_secs: f32) -> f32 {
    let period = f64::from(period_secs.max(0.001));
    let phase = (time / period).rem_euclid(1.0);
    let wave = 0.5 - 0.5 * (std::f64::consts::TAU * phase).cos();
    wave.clamp(0.0, 1.0) as f32
}

/// Cached check for the `M725_GUI_REDUCED_MOTION` opt-out.
fn reduced() -> bool {
    static REDUCED: OnceLock<bool> = OnceLock::new();
    *REDUCED.get_or_init(|| {
        let raw = std::env::var("M725_GUI_REDUCED_MOTION").ok();
        reduced_value(raw.as_deref())
    })
}

fn reduced_value(raw: Option<&str>) -> bool {
    raw.map(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
    .unwrap_or(false)
}

/// Ease-out curve for fades and slides: fast departure, soft landing.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Fade a UI scope without making its first frame vanish completely: `floor`
/// is the minimum opacity (use `0.0` for overlays, around `0.35` for pages).
pub fn fade(ui: &mut Ui, t: f32, floor: f32) {
    let floor = floor.clamp(0.0, 1.0);
    let opacity = floor + (1.0 - floor) * ease_out(t);
    ui.set_opacity(opacity);
}

/// Vertical travel in pixels for a settling element (`0` when fully in place).
pub fn settle_y(t: f32, travel: f32) -> f32 {
    (1.0 - ease_out(t)) * travel
}

/// Fade an accent/warning colour in with a transition, keeping the resting
/// colour untouched at `t == 1`.
pub fn tint<'a>(color: egui::Color32, t: f32) -> egui::Color32 {
    theme::mix(color, color, t.clamp(0.0, 1.0))
}

/// The default base duration; kept here so call sites read in one vocabulary.
pub const BASE: f32 = MOTION_BASE;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_out_is_monotonic_and_lands_exactly() {
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        let mut previous = 0.0;
        for step in 1..=10 {
            let value = ease_out(step as f32 / 10.0);
            assert!(value > previous);
            previous = value;
        }
        assert_eq!(ease_out(-1.0), 0.0);
        assert_eq!(ease_out(4.0), 1.0);
    }

    #[test]
    fn ease_out_departs_faster_than_it_lands() {
        // Ease-out means most of the travel happens in the first half.
        assert!(ease_out(0.5) > 0.5);
        assert!(ease_out(0.25) > 0.25);
    }

    #[test]
    fn settle_travel_reaches_zero() {
        assert_eq!(settle_y(1.0, 6.0), 0.0);
        assert!((settle_y(0.0, 6.0) - 6.0).abs() < f32::EPSILON);
    }

    #[test]
    fn breathe_is_a_slow_periodic_zero_to_one_wave() {
        assert!(breathe(0.0, 6.0).abs() < 1e-6);
        assert!((breathe(3.0, 6.0) - 1.0).abs() < 1e-6);
        assert!((breathe(6.0, 6.0)).abs() < 1e-6);
        assert!((breathe(9.0, 6.0) - 1.0).abs() < 1e-6, "wave repeats");
        let mut previous = 0.0;
        for step in 1..=10 {
            let value = breathe(step as f64 * 0.3, 6.0);
            assert!((0.0..=1.0).contains(&value), "{value}");
            assert!(value >= previous, "first half rises monotonically");
            previous = value;
        }
        assert!(breathe(-1.5, 6.0) >= 0.0);
    }

    #[test]
    fn reduced_motion_flag_accepts_common_truthy_values() {
        for value in ["1", "true", "TRUE", " yes ", "On"] {
            assert!(reduced_value(Some(value)), "{value}");
        }
        for value in [None, Some(""), Some("0"), Some("false"), Some("off")] {
            assert!(!reduced_value(value), "{value:?}");
        }
    }
}
