//! Hand-drawn vector icons for `m725-gui`.
//!
//! Every glyph is painted with egui's painter on a 16-unit grid, so the app
//! carries no icon font or emoji in its UI. There is one icon set, one box
//! size ([`ICON_SIZE`] = 16 px) and one stroke weight ([`ICON_STROKE`] = 1.6),
//! applied by [`paint_sized`] for every UI icon.

use std::sync::OnceLock;

use egui::{
    Color32, Context, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, TextureHandle,
    TextureOptions,
};

/// The single box size for every UI icon, in logical points.
pub const ICON_SIZE: f32 = 16.0;
/// The single stroke width for every UI icon, in logical points.
pub const ICON_STROKE: f32 = 1.6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// House outline — Overview / home.
    Home,
    /// Stacked layers — DPI stages (Presets page).
    Layers,
    /// Speedometer — polling rate (Performance page).
    Gauge,
    /// Mouse outline - buttons / app mark.
    Mouse,
    /// List lines with a play mark - macros.
    Macro,
    /// Archive box - backups.
    Backups,
    /// Rotate clockwise — refresh.
    Refresh,
    /// Rotate counter-clockwise — restore / discard.
    Restore,
    Save,
    Check,
    Close,
    Warning,
    Error,
    Info,
    Lock,
    Flask,
    Plus,
    Minus,
    ChevronDown,
    /// Waste bin — delete a saved profile.
    Trash,
    /// Drafting arrow — redline old value to new value.
    ArrowRight,
    /// Battery outline with a level bar — Overview battery chip.
    Battery,
    /// Lightning bolt — compact charging state in an Overview battery chip.
    Bolt,
}

fn pt(rect: Rect, x: f32, y: f32) -> Pos2 {
    Pos2::new(
        rect.left() + x * rect.width() / 16.0,
        rect.top() + y * rect.height() / 16.0,
    )
}

fn line(painter: &Painter, rect: Rect, stroke: Stroke, pts: &[(f32, f32)]) {
    let points: Vec<Pos2> = pts.iter().map(|&(x, y)| pt(rect, x, y)).collect();
    painter.add(Shape::line(points, stroke));
}

fn closed(painter: &Painter, rect: Rect, stroke: Stroke, pts: &[(f32, f32)]) {
    let points: Vec<Pos2> = pts.iter().map(|&(x, y)| pt(rect, x, y)).collect();
    painter.add(Shape::closed_line(points, stroke));
}

fn rrect(
    painter: &Painter,
    rect: Rect,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    radius_grid: f32,
    stroke: Stroke,
    fill: Color32,
) {
    let r = Rect::from_min_max(pt(rect, x0, y0), pt(rect, x1, y1));
    let radius = ((radius_grid * rect.width() / 16.0).round() as u8).max(1);
    painter.rect(
        r,
        CornerRadius::same(radius),
        fill,
        stroke,
        StrokeKind::Middle,
    );
}

fn dot(painter: &Painter, rect: Rect, cx: f32, cy: f32, r_grid: f32, color: Color32) {
    painter.circle_filled(pt(rect, cx, cy), r_grid * rect.width() / 16.0, color);
}

fn ring(painter: &Painter, rect: Rect, cx: f32, cy: f32, r_grid: f32, stroke: Stroke) {
    painter.circle_stroke(pt(rect, cx, cy), r_grid * rect.width() / 16.0, stroke);
}

fn arc_points(cx: f32, cy: f32, r: f32, from_deg: f32, to_deg: f32, steps: usize) -> Vec<(f32, f32)> {
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let a = (from_deg + (to_deg - from_deg) * t).to_radians();
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// Clockwise rotation arc from top-right around to top-left (300° sweep),
/// with an arrowhead at one end: `arrow_at_left_end = true` gives the
/// clockwise "refresh" glyph, `false` gives the counter-clockwise "restore".
fn rotation_arc(painter: &Painter, rect: Rect, stroke: Stroke, color: Color32, arrow_at_left_end: bool) {
    let points = arc_points(8.0, 8.0, 5.3, -60.0, 240.0, 30);
    painter.add(Shape::line(
        points.iter().map(|&(x, y)| pt(rect, x, y)).collect::<Vec<_>>(),
        stroke,
    ));

    // Endpoint and travel direction for the arrow tip.
    let (end_x, end_y, dir_x, dir_y) = if arrow_at_left_end {
        let a = 240f32.to_radians();
        (8.0 + 5.3 * a.cos(), 8.0 + 5.3 * a.sin(), -a.sin(), a.cos())
    } else {
        let a = (-60f32).to_radians();
        (8.0 + 5.3 * a.cos(), 8.0 + 5.3 * a.sin(), a.sin(), -a.cos())
    };
    let tip = (end_x + dir_x * 1.8, end_y + dir_y * 1.8);
    let back = (tip.0 - dir_x * 2.0, tip.1 - dir_y * 2.0);
    // Perpendicular of the travel direction.
    let perp = (-dir_y, dir_x);
    let barb_a = (back.0 + perp.0 * 1.7, back.1 + perp.1 * 1.7);
    let barb_b = (back.0 - perp.0 * 1.7, back.1 - perp.1 * 1.7);
    line(painter, rect, stroke, &[barb_a, tip, barb_b]);
    let _ = color;
}

/// Paint `icon` inside `rect`. `rect` is expected to be square (it is
/// letterboxed to a square matching the shorter side if not).
pub fn paint(painter: &Painter, icon: Icon, rect: Rect, color: Color32, stroke_width: f32) {
    let side = rect.width().min(rect.height());
    let rect = Rect::from_center_size(rect.center(), egui::vec2(side, side));
    let stroke = Stroke::new(stroke_width, color);

    match icon {
        Icon::Home => {
            line(painter, rect, stroke, &[(2.2, 7.4), (8.0, 2.5), (13.8, 7.4)]);
            line(
                painter,
                rect,
                stroke,
                &[(3.8, 6.4), (3.8, 13.4), (12.2, 13.4), (12.2, 6.4)],
            );
            line(
                painter,
                rect,
                stroke,
                &[(6.6, 13.4), (6.6, 9.4), (9.4, 9.4), (9.4, 13.4)],
            );
        }
        Icon::Layers => {
            closed(painter, rect, stroke, &[(8.0, 2.0), (14.0, 5.2), (8.0, 8.4), (2.0, 5.2)]);
            line(painter, rect, stroke, &[(2.0, 8.2), (8.0, 11.4), (14.0, 8.2)]);
            line(painter, rect, stroke, &[(2.0, 11.2), (8.0, 14.4), (14.0, 11.2)]);
        }
        Icon::Gauge => {
            let points = arc_points(8.0, 10.6, 6.2, 180.0, 360.0, 18);
            painter.add(Shape::line(
                points.iter().map(|&(x, y)| pt(rect, x, y)).collect::<Vec<_>>(),
                stroke,
            ));
            line(painter, rect, stroke, &[(8.0, 10.6), (11.3, 5.9)]);
            dot(painter, rect, 8.0, 10.6, 1.05, color);
        }
        Icon::Mouse => {
            rrect(painter, rect, 4.6, 1.6, 11.4, 14.4, 3.4, stroke, Color32::TRANSPARENT);
            line(painter, rect, stroke, &[(4.8, 6.6), (11.2, 6.6)]);
            line(painter, rect, stroke, &[(8.0, 3.0), (8.0, 5.2)]);
        }
        Icon::Macro => {
            // Three step lines on the left, a play mark on the right.
            line(painter, rect, stroke, &[(2.2, 4.2), (8.4, 4.2)]);
            line(painter, rect, stroke, &[(2.2, 8.0), (8.4, 8.0)]);
            line(painter, rect, stroke, &[(2.2, 11.8), (6.4, 11.8)]);
            closed(
                painter,
                rect,
                stroke,
                &[(9.8, 5.4), (14.0, 8.0), (9.8, 10.6)],
            );
        }
        Icon::Backups => {
            rrect(painter, rect, 2.0, 2.8, 14.0, 5.9, 1.0, stroke, Color32::TRANSPARENT);
            line(
                painter,
                rect,
                stroke,
                &[(3.3, 5.9), (3.3, 12.6), (4.2, 13.6), (11.8, 13.6), (12.7, 12.6), (12.7, 5.9)],
            );
            line(painter, rect, stroke, &[(6.2, 9.0), (9.8, 9.0)]);
        }
        Icon::Refresh => rotation_arc(painter, rect, stroke, color, true),
        Icon::Restore => rotation_arc(painter, rect, stroke, color, false),
        Icon::Save => {
            line(painter, rect, stroke, &[(8.0, 2.0), (8.0, 9.6)]);
            line(painter, rect, stroke, &[(5.0, 6.8), (8.0, 9.8), (11.0, 6.8)]);
            line(painter, rect, stroke, &[(2.8, 10.6), (2.8, 13.6), (13.2, 13.6), (13.2, 10.6)]);
        }
        Icon::Check => {
            line(painter, rect, stroke, &[(3.0, 8.4), (6.6, 12.0), (13.0, 4.6)]);
        }
        Icon::Close => {
            line(painter, rect, stroke, &[(4.2, 4.2), (11.8, 11.8)]);
            line(painter, rect, stroke, &[(11.8, 4.2), (4.2, 11.8)]);
        }
        Icon::Warning => {
            closed(painter, rect, stroke, &[(8.0, 2.0), (14.5, 13.8), (1.5, 13.8)]);
            line(painter, rect, stroke, &[(8.0, 6.2), (8.0, 9.8)]);
            dot(painter, rect, 8.0, 11.9, 0.9, color);
        }
        Icon::Error => {
            ring(painter, rect, 8.0, 8.0, 5.8, stroke);
            line(painter, rect, stroke, &[(5.7, 5.7), (10.3, 10.3)]);
            line(painter, rect, stroke, &[(10.3, 5.7), (5.7, 10.3)]);
        }
        Icon::Info => {
            ring(painter, rect, 8.0, 8.0, 5.8, stroke);
            line(painter, rect, stroke, &[(8.0, 7.2), (8.0, 11.2)]);
            dot(painter, rect, 8.0, 4.9, 0.95, color);
        }
        Icon::Lock => {
            rrect(painter, rect, 3.8, 7.3, 12.2, 13.6, 1.3, stroke, Color32::TRANSPARENT);
            let points = arc_points(8.0, 7.3, 3.0, 180.0, 360.0, 12);
            painter.add(Shape::line(
                points.iter().map(|&(x, y)| pt(rect, x, y)).collect::<Vec<_>>(),
                stroke,
            ));
            dot(painter, rect, 8.0, 10.4, 0.9, color);
        }
        Icon::Flask => {
            line(
                painter,
                rect,
                stroke,
                &[(6.0, 2.4), (6.0, 6.6), (2.8, 13.2), (13.2, 13.2), (10.0, 6.6), (10.0, 2.4)],
            );
            line(painter, rect, stroke, &[(4.8, 2.4), (11.2, 2.4)]);
            line(painter, rect, stroke, &[(4.5, 10.2), (11.5, 10.2)]);
        }
        Icon::Plus => {
            line(painter, rect, stroke, &[(8.0, 3.2), (8.0, 12.8)]);
            line(painter, rect, stroke, &[(3.2, 8.0), (12.8, 8.0)]);
        }
        Icon::Minus => {
            line(painter, rect, stroke, &[(3.2, 8.0), (12.8, 8.0)]);
        }
        Icon::ChevronDown => {
            line(painter, rect, stroke, &[(4.0, 6.0), (8.0, 10.0), (12.0, 6.0)]);
        }
        Icon::Trash => {
            line(painter, rect, stroke, &[(3.2, 4.6), (12.8, 4.6)]);
            line(painter, rect, stroke, &[(6.1, 4.6), (6.7, 2.6), (9.3, 2.6), (9.9, 4.6)]);
            line(
                painter,
                rect,
                stroke,
                &[(4.6, 4.6), (5.4, 13.4), (10.6, 13.4), (11.4, 4.6)],
            );
            line(painter, rect, stroke, &[(6.9, 7.1), (6.9, 11.1)]);
            line(painter, rect, stroke, &[(9.1, 7.1), (9.1, 11.1)]);
        }
        Icon::ArrowRight => {
            line(painter, rect, stroke, &[(2.6, 8.0), (13.0, 8.0)]);
            line(painter, rect, stroke, &[(9.2, 4.6), (13.2, 8.0), (9.2, 11.4)]);
        }
        Icon::Battery => {
            rrect(painter, rect, 1.8, 4.6, 12.6, 11.4, 1.8, stroke, Color32::TRANSPARENT);
            line(painter, rect, stroke, &[(13.8, 6.9), (13.8, 9.1)]);
        }
        Icon::Bolt => {
            closed(
                painter,
                rect,
                stroke,
                &[
                    (8.7, 1.6),
                    (2.6, 9.2),
                    (8.0, 9.2),
                    (7.3, 14.4),
                    (13.4, 6.8),
                    (8.0, 6.8),
                ],
            );
        }
    }
}

/// Side length of the embedded app-mark PNG, in pixels.
pub const MARK_SIZE: usize = 256;
const MARK_PNG: &[u8] = include_bytes!("../assets/m725-mark.png");

/// Decode the embedded app mark once. The PNG is the approved tile crop with
/// transparent rounded corners, so it paints straight into the given square.
fn mark_image() -> Option<&'static egui::ColorImage> {
    static MARK: OnceLock<Option<egui::ColorImage>> = OnceLock::new();
    MARK.get_or_init(|| {
        let decoded = image::load_from_memory(MARK_PNG).ok()?.to_rgba8();
        let size = [decoded.width() as usize, decoded.height() as usize];
        if size != [MARK_SIZE, MARK_SIZE] {
            return None;
        }
        Some(egui::ColorImage::from_rgba_unmultiplied(size, decoded.as_raw()))
    })
    .as_ref()
}

/// Upload the mark once per egui context and cache the handle in temp data.
fn mark_texture(ctx: &Context) -> Option<TextureHandle> {
    let id = egui::Id::unique("app-mark-texture");
    if let Some(handle) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
        return Some(handle);
    }
    let image = mark_image()?;
    let options = TextureOptions {
        mipmap_mode: Some(egui::TextureFilter::Linear),
        ..TextureOptions::LINEAR
    };
    let handle = ctx.load_texture("app-mark", image.clone(), options);
    ctx.data_mut(|data| data.insert_temp(id, handle.clone()));
    Some(handle)
}

/// Native window icon data from the same embedded logo tile (straight RGBA).
pub fn mark_icon_data() -> Option<egui::IconData> {
    let decoded = image::load_from_memory(MARK_PNG).ok()?.to_rgba8();
    if decoded.dimensions() != (MARK_SIZE as u32, MARK_SIZE as u32) {
        return None;
    }
    Some(egui::IconData {
        rgba: decoded.into_raw(),
        width: MARK_SIZE as u32,
        height: MARK_SIZE as u32,
    })
}

/// Paint the M725 Control app mark: the approved graphite tile with the
/// brushed-silver mouse/M emblem and steel-blue wheel accent. The shadow uses
/// the shared mark token; if the embedded PNG ever fails to decode, the old
/// primitive mouse tile paints as a fallback.
pub fn paint_mark(painter: &Painter, rect: Rect) {
    let side = rect.width().min(rect.height());
    let r = Rect::from_center_size(rect.center(), egui::vec2(side, side));
    let radius = ((side * 0.24).round() as u8).clamp(6, 24);
    painter.add(crate::theme::SHADOW_MARK().as_shape(r, CornerRadius::same(radius)));
    if let Some(texture) = mark_texture(painter.ctx()) {
        painter.image(
            texture.id(),
            r,
            Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        return;
    }
    paint_mark_fallback(painter, r, radius);
}

fn paint_mark_fallback(painter: &Painter, r: Rect, radius: u8) {
    painter.rect(
        r,
        CornerRadius::same(radius),
        crate::theme::SURFACE(),
        Stroke::new(1.0, crate::theme::BORDER()),
        StrokeKind::Inside,
    );
    let c = r.center();
    let glyph_size = r.width() * 0.62;
    let glyph = Rect::from_center_size(c, egui::vec2(glyph_size, glyph_size));
    paint(painter, Icon::Mouse, glyph, crate::theme::TEXT(), ICON_STROKE);
    let led_y = glyph.top() + glyph.height() * 4.1 / 16.0;
    painter.circle_filled(
        egui::pos2(glyph.center().x, led_y),
        (r.width() * 0.045).max(2.0),
        crate::theme::ACCENT(),
    );
}

/// Paint an icon at the one shared size and stroke, centered in `rect`.
pub fn paint_sized(painter: &Painter, icon: Icon, rect: Rect, color: Color32) {
    let box_rect = Rect::from_center_size(rect.center(), egui::vec2(ICON_SIZE, ICON_SIZE));
    paint(painter, icon, box_rect, color, ICON_STROKE);
}

/// Paint the battery glyph in `rect` at `size` points with an optional
/// charge-level fill bar inside the body; `None` leaves the body empty
/// (unavailable reading). `color` is the outline, `fill_color` the level bar.
pub fn paint_battery(
    painter: &Painter,
    rect: Rect,
    color: Color32,
    fill_percent: Option<u8>,
    fill_color: Color32,
    size: f32,
    stroke_width: f32,
) {
    let box_rect = Rect::from_center_size(rect.center(), egui::vec2(size, size));
    paint(painter, Icon::Battery, box_rect, color, stroke_width);
    let Some(percent) = fill_percent else {
        return;
    };
    if let Some(fill) = battery_fill_rect(box_rect, percent) {
        let radius = ((size / 16.0).round() as u8).max(1);
        painter.rect_filled(fill, CornerRadius::same(radius), fill_color);
    }
}

/// Charge-level bar inside the battery body, in the 16-grid. Kept clear of
/// the outline stroke (body 1.8..12.6 by 4.6..11.4, 1.6 px stroke) so a nearly
/// full battery still reads as an outlined glyph rather than a solid capsule.
fn battery_fill_rect(box_rect: Rect, percent: u8) -> Option<Rect> {
    let width = 6.8 * f32::from(percent.min(100)) / 100.0;
    if width < 0.6 {
        return None;
    }
    Some(Rect::from_min_max(
        pt(box_rect, 3.8, 6.4),
        pt(box_rect, 3.8 + width, 9.6),
    ))
}

/// Allocate an inline icon (non-interactive) and paint it at 16 px.
pub fn icon_ui(ui: &mut egui::Ui, icon: Icon, color: Color32) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ICON_SIZE, ICON_SIZE), egui::Sense::hover());
    paint_sized(ui.painter(), icon, rect, color);
    response
}

/// Allocate an inline icon aligned with the current text row.
pub fn inline(ui: &mut egui::Ui, icon: Icon, color: Color32) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(ICON_SIZE, ICON_SIZE), egui::Sense::hover());
    paint_sized(ui.painter(), icon, rect, color);
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icon_box() -> Rect {
        Rect::from_min_size(Pos2::ZERO, egui::vec2(ICON_SIZE, ICON_SIZE))
    }

    #[test]
    fn mark_asset_is_embedded_transparent_tile() {
        let image = mark_image().expect("embedded app mark should decode");
        let size = image.resolution();
        assert_eq!(size, [MARK_SIZE, MARK_SIZE]);
        let pixels = image.pixels();
        assert_eq!(pixels.first().map(|p| p.a()), Some(0));
        assert_eq!(pixels.last().map(|p| p.a()), Some(0));
        let mid = MARK_SIZE / 2;
        let center = pixels[mid * MARK_SIZE + mid];
        assert_eq!(center.a(), 255);
        assert!(
            center.r() < 80 && center.g() < 80 && center.b() < 90,
            "centre should be the graphite tile, got {center:?}"
        );
        assert!(
            pixels
                .iter()
                .any(|p| p.a() > 200 && p.b() > p.r().saturating_add(20)),
            "steel-blue wheel accent should be visible"
        );
        let icon = mark_icon_data().expect("window icon data");
        assert_eq!((icon.width, icon.height), (MARK_SIZE as u32, MARK_SIZE as u32));
        assert_eq!(icon.rgba.len(), MARK_SIZE * MARK_SIZE * 4);
        assert_eq!(icon.rgba[3], 0);
    }

    #[test]
    fn enlarged_battery_fill_stays_clear_of_its_thicker_outline() {
        // Overview chip uses a 22 px glyph with a 2.0 px stroke.
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(22.0, 22.0));
        let stroke = 2.0;
        let full = battery_fill_rect(rect, 100).expect("full charge draws a fill bar");
        let inner_left = 1.8 * rect.width() / 16.0 + stroke * 0.5;
        let inner_right = 12.6 * rect.width() / 16.0 - stroke * 0.5;
        let inner_top = 4.6 * rect.height() / 16.0 + stroke * 0.5;
        let inner_bottom = 11.4 * rect.height() / 16.0 - stroke * 0.5;
        assert!(full.left() - inner_left >= 1.0, "{full:?}");
        assert!(inner_right - full.right() >= 1.0, "{full:?}");
        assert!(full.top() - inner_top >= 1.0, "{full:?}");
        assert!(inner_bottom - full.bottom() >= 1.0, "{full:?}");
    }

    #[test]
    fn battery_fill_stays_clear_of_the_outline_at_full_charge() {
        let rect = icon_box();
        let full = battery_fill_rect(rect, 100).expect("full charge draws a fill bar");

        // Inner edge of the 1.6 px outline on the 16-grid (body 1.8..12.6 by
        // 4.6..11.4): the bar keeps a visible gap so 95-100% still reads as
        // an outlined battery, not a solid capsule.
        let inner_left = 1.8 * rect.width() / 16.0 + ICON_STROKE * 0.5;
        let inner_right = 12.6 * rect.width() / 16.0 - ICON_STROKE * 0.5;
        let inner_top = 4.6 * rect.height() / 16.0 + ICON_STROKE * 0.5;
        let inner_bottom = 11.4 * rect.height() / 16.0 - ICON_STROKE * 0.5;
        assert!(full.left() - inner_left >= 0.9, "{full:?}");
        assert!(inner_right - full.right() >= 0.9, "{full:?}");
        assert!(full.top() - inner_top >= 0.8, "{full:?}");
        assert!(inner_bottom - full.bottom() >= 0.8, "{full:?}");

        assert_eq!(battery_fill_rect(rect, 0), None);
        assert_eq!(battery_fill_rect(rect, 4), None);
        let half = battery_fill_rect(rect, 50).expect("50% draws a bar");
        assert!((half.left() - full.left()).abs() < f32::EPSILON);
        assert!(half.width() < full.width());
        assert!((half.width() - full.width() * 0.5).abs() < 0.01);
        assert_eq!(battery_fill_rect(rect, 250), Some(full));
    }
}
