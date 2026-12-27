//! Shared controls for the brushed-silver UI: one control height, one radius
//! ladder, one icon box, one focus ring, and clear hover, pressed, focused and
//! disabled states.
//!
//! Every interactive widget paints its own states, carries an AccessKit role
//! and name, and settles with a short ease-out transition from `motion.rs`.
//! Brushed-silver surfaces are painted as a quiet two-stop vertical gradient
//! (`METAL_TOP` → `METAL_BOTTOM`) with dark ink.

use egui::accesskit::Role;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Frame, Key, Label, Layout, Margin, Painter,
    Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
};

use crate::icons::{self, Icon};
use crate::motion;
use crate::theme::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    /// Brushed-silver seal; one primary action per screen at most.
    Primary,
    /// Graphite filled button for routine actions.
    Secondary,
    /// Text-only quiet action.
    Ghost,
}

/// Draw a 2px keyboard focus ring just outside a control.
pub fn focus_ring(painter: &Painter, rect: Rect, radius: u8) {
    let ring = rect.expand(2.0);
    painter.rect_stroke(
        ring,
        CornerRadius::same(radius.saturating_add(2)),
        Stroke::new(2.0, ACCENT_INK()),
        StrokeKind::Inside,
    );
}

/// 1px white highlight along the top inner edge of a rounded card or control.
pub fn top_highlight(painter: &Painter, rect: Rect, radius: u8) {
    let inset = f32::from(radius) + 1.0;
    let y = rect.top() + 1.5;
    if rect.width() > inset * 2.0 + 2.0 {
        painter.line_segment(
            [pos2(rect.left() + inset, y), pos2(rect.right() - inset, y)],
            Stroke::new(1.0, HIGHLIGHT()),
        );
    }
}

/// Paint a soft ambient shadow behind a rounded rect.
pub fn soft_shadow(painter: &Painter, rect: Rect, radius: u8, shadow: egui::epaint::Shadow) {
    painter.add(shadow.as_shape(rect, CornerRadius::same(radius)));
}

/// Paint a smooth vertical gradient clipped to a rounded rectangle. Rows are
/// half a logical pixel high so the curved corners stay clean at every scale.
pub fn paint_vertical_gradient(
    painter: &Painter,
    rect: Rect,
    radius: u8,
    top: Color32,
    bottom: Color32,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let r = f32::from(radius)
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5);
    let rows = ((rect.height() * 2.0).ceil() as usize).max(1);
    let row_h = rect.height() / rows as f32;
    for i in 0..rows {
        let y0 = rect.top() + i as f32 * row_h;
        let y1 = (y0 + row_h).min(rect.bottom());
        let yc = (y0 + y1) * 0.5;
        let inset = if r > 0.0 && yc < rect.top() + r {
            let dy = r - (yc - rect.top());
            r - (r * r - dy * dy).max(0.0).sqrt()
        } else if r > 0.0 && yc > rect.bottom() - r {
            let dy = r - (rect.bottom() - yc);
            r - (r * r - dy * dy).max(0.0).sqrt()
        } else {
            0.0
        };
        let t = ((yc - rect.top()) / rect.height()).clamp(0.0, 1.0);
        let row = Rect::from_min_max(
            pos2(rect.left() + inset, y0),
            pos2(rect.right() - inset, y1),
        );
        if row.width() > 0.0 {
            painter.rect_filled(row, 0, mix(top, bottom, t));
        }
    }
}

/// Paint a circular brushed-silver disc (slider thumb) with a matching edge.
fn paint_metal_disc(painter: &Painter, center: egui::Pos2, radius: f32, top: Color32, bottom: Color32) {
    let rect = Rect::from_center_size(center, vec2(radius * 2.0, radius * 2.0));
    paint_vertical_gradient(painter, rect, radius.round() as u8, top, bottom);
}

/// Crisp card surface with a 1px border, 12px radius, equal 16px padding and
/// a quiet ambient shadow.
pub fn card_frame(fill: Color32, border: Color32) -> Frame {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(CARD_PADDING))
        .shadow(SHADOW_CARD())
}

/// A painted action button with an optional leading 16px icon. Every button is
/// 40px tall and uses 16px horizontal padding.
pub fn button(
    ui: &mut Ui,
    label: &str,
    icon: Option<Icon>,
    kind: ButtonKind,
    enabled: bool,
) -> Response {
    let font = strong(TYPE_BODY);
    let measured = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), Color32::PLACEHOLDER);
    let icon_gap = if icon.is_some() {
        icons::ICON_SIZE + SPACE_2
    } else {
        0.0
    };
    let width = (measured.size().x + icon_gap + SPACE_8)
        .max(CONTROL_HEIGHT + SPACE_2)
        .ceil();
    let height = CONTROL_HEIGHT;

    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), sense);

    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let focused = enabled && response.has_focus();
    let hover_t = motion::progress(
        ui.ctx(),
        response.id.with("btn-hover"),
        hovered || pressed,
        MOTION_FAST,
    );
    let radius = RADIUS_BUTTON;
    let painter = ui.painter();

    match kind {
        ButtonKind::Primary => {
            if enabled && !pressed {
                soft_shadow(painter, rect, radius, SHADOW_PRIMARY());
            }
            let (top, bottom, border, fg) = if !enabled {
                (
                    SURFACE_ACTIVE(),
                    SURFACE_ACTIVE(),
                    BORDER(),
                    TEXT_DISABLED(),
                )
            } else if pressed {
                (
                    METAL_ACTIVE_TOP(),
                    METAL_ACTIVE_BOTTOM(),
                    METAL_ACTIVE_BORDER(),
                    METAL_INK(),
                )
            } else {
                (
                    mix(METAL_TOP(), METAL_HOVER_TOP(), hover_t),
                    mix(METAL_BOTTOM(), METAL_HOVER_BOTTOM(), hover_t),
                    mix(METAL_BORDER(), METAL_HOVER_BORDER(), hover_t),
                    METAL_INK(),
                )
            };
            paint_vertical_gradient(painter, rect, radius, top, bottom);
            painter.rect_stroke(
                rect,
                CornerRadius::same(radius),
                Stroke::new(1.0, border),
                StrokeKind::Inside,
            );
            paint_button_content(painter, rect, label, icon, fg, pressed);
        }
        ButtonKind::Secondary => {
            if enabled && !pressed {
                soft_shadow(painter, rect, radius, SHADOW_BUTTON());
            }
            let (fill, border, fg) = if !enabled {
                (SURFACE(), BORDER(), TEXT_DISABLED())
            } else if pressed {
                (SURFACE_ACTIVE(), ACCENT_INK(), TEXT())
            } else {
                (
                    mix(CARD(), SURFACE_HOVER(), hover_t),
                    mix(BORDER_STRONG(), ACCENT(), hover_t),
                    TEXT(),
                )
            };
            painter.rect(
                rect,
                CornerRadius::same(radius),
                fill,
                Stroke::new(1.0, border),
                StrokeKind::Inside,
            );
            if enabled && !pressed {
                top_highlight(painter, rect, radius);
            }
            paint_button_content(painter, rect, label, icon, fg, pressed);
        }
        ButtonKind::Ghost => {
            let (fg, hot) = if !enabled {
                (TEXT_DISABLED(), SURFACE_HOVER())
            } else if pressed {
                (TEXT(), SURFACE_ACTIVE())
            } else {
                (mix(TEXT_SECONDARY(), TEXT(), hover_t), SURFACE_HOVER())
            };
            if enabled {
                let alpha = if pressed {
                    255
                } else {
                    (hover_t * 255.0).round() as u8
                };
                if alpha > 0 {
                    painter.rect_filled(
                        rect,
                        CornerRadius::same(radius),
                        Color32::from_rgba_unmultiplied(
                            hot.r(),
                            hot.g(),
                            hot.b(),
                            alpha,
                        ),
                    );
                }
            }
            paint_button_content(painter, rect, label, icon, fg, pressed);
        }
    }

    if focused {
        focus_ring(painter, rect, radius);
    }

    if enabled {
        response = response.on_hover_cursor(CursorIcon::PointingHand);
        let activated = response.clicked()
            || (response.has_focus()
                && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space)));
        if activated {
            response.mark_changed();
        }
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    response
}

fn paint_button_content(
    painter: &Painter,
    rect: Rect,
    label: &str,
    icon: Option<Icon>,
    fg: Color32,
    pressed: bool,
) {
    let font = strong(TYPE_BODY);
    let galley = painter.layout_no_wrap(label.to_owned(), font, fg);
    let icon_gap = if icon.is_some() {
        icons::ICON_SIZE + SPACE_2
    } else {
        0.0
    };
    let content_w = icon_gap + galley.size().x;
    let start_x = rect.center().x - content_w / 2.0;
    let press_dy = if pressed { 1.0 } else { 0.0 };
    if let Some(icon) = icon {
        let icon_rect = Rect::from_center_size(
            pos2(start_x + icons::ICON_SIZE / 2.0, rect.center().y + press_dy),
            vec2(icons::ICON_SIZE, icons::ICON_SIZE),
        );
        icons::paint_sized(painter, icon, icon_rect, fg);
    }
    let text_pos = pos2(
        start_x + icon_gap,
        rect.center().y - galley.size().y / 2.0 + press_dy,
    );
    painter.galley(text_pos, galley, fg);
}

pub fn primary_button(ui: &mut Ui, label: &str, icon: Option<Icon>, enabled: bool) -> Response {
    button(ui, label, icon, ButtonKind::Primary, enabled)
}

pub fn secondary_button(ui: &mut Ui, label: &str, icon: Option<Icon>, enabled: bool) -> Response {
    button(ui, label, icon, ButtonKind::Secondary, enabled)
}

pub fn ghost_button(ui: &mut Ui, label: &str, icon: Option<Icon>, enabled: bool) -> Response {
    button(ui, label, icon, ButtonKind::Ghost, enabled)
}

/// A square 40×40 icon-only button (steppers, dismiss controls).
///
/// `accessible_name` is the name exposed to screen readers (AccessKit/UI
/// Automation); it must describe the action because the button has no text.
pub fn icon_button(ui: &mut Ui, icon: Icon, enabled: bool, accessible_name: &str) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let side = CONTROL_HEIGHT;
    let (rect, mut response) = ui.allocate_exact_size(vec2(side, side), sense);
    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let focused = enabled && response.has_focus();
    let t = motion::progress(
        ui.ctx(),
        response.id.with("icon-hover"),
        hovered || pressed,
        MOTION_FAST,
    );
    let (fill, border, fg) = if !enabled {
        (SURFACE(), BORDER(), TEXT_DISABLED())
    } else if pressed {
        (SURFACE_ACTIVE(), ACCENT_INK(), TEXT())
    } else {
        (
            mix(CARD(), SURFACE_HOVER(), t),
            mix(BORDER_STRONG(), ACCENT(), t),
            mix(TEXT_SECONDARY(), TEXT(), t),
        )
    };
    let radius = RADIUS_BUTTON;
    let painter = ui.painter();
    if enabled && !pressed {
        soft_shadow(painter, rect, radius, SHADOW_BUTTON());
    }
    painter.rect(
        rect,
        CornerRadius::same(radius),
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    if enabled && !pressed {
        top_highlight(painter, rect, radius);
    }
    if focused {
        focus_ring(painter, rect, radius);
    }
    let dy = if pressed { 1.0 } else { 0.0 };
    let icon_rect = Rect::from_center_size(rect.center() + vec2(0.0, dy), vec2(icons::ICON_SIZE, icons::ICON_SIZE));
    icons::paint_sized(painter, icon, icon_rect, fg);

    if enabled {
        response = response.on_hover_cursor(CursorIcon::PointingHand);
        let activated = response.clicked()
            || (response.has_focus()
                && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)));
        if activated {
            response.mark_changed();
        }
    }
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, accessible_name));
    response
}

/// A 48×24 slide switch. Off is a recessed graphite track; on is a small
/// brushed-silver track with dark ink, so the state reads at a glance.
pub fn toggle(ui: &mut Ui, on: bool, enabled: bool, label: &str) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, mut response) = ui.allocate_exact_size(vec2(48.0, 24.0), sense);

    let progress = motion::progress(ui.ctx(), response.id.with("toggle-knob"), on, MOTION_FAST);
    let hovered = enabled && response.hovered();
    let hover_t = motion::progress(
        ui.ctx(),
        response.id.with("toggle-hover"),
        hovered,
        MOTION_FAST,
    );
    let focused = enabled && response.has_focus();

    let painter = ui.painter();
    let track_radius = 12;
    if enabled {
        let off_top = mix(TRACK_BG(), SURFACE_HOVER(), hover_t);
        let off_bottom = off_top;
        let top = mix(off_top, mix(METAL_TOP(), METAL_HOVER_TOP(), hover_t), progress);
        let bottom = mix(
            off_bottom,
            mix(METAL_BOTTOM(), METAL_HOVER_BOTTOM(), hover_t),
            progress,
        );
        paint_vertical_gradient(painter, rect, track_radius, top, bottom);
        let border = mix(
            mix(BORDER(), BORDER_STRONG(), 0.55 + 0.25 * hover_t),
            mix(METAL_BORDER(), METAL_HOVER_BORDER(), hover_t),
            progress,
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(track_radius),
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
    } else {
        painter.rect(
            rect,
            CornerRadius::same(track_radius),
            SURFACE_ACTIVE(),
            Stroke::new(1.0, BORDER()),
            StrokeKind::Inside,
        );
    }

    let knob_d = 16.0;
    let knob_x = rect.left() + SPACE_1 + progress * (rect.width() - SPACE_2 - knob_d);
    let knob_center = pos2(knob_x + knob_d / 2.0, rect.center().y);
    if enabled {
        painter.circle_filled(
            knob_center + vec2(0.0, 1.0),
            knob_d / 2.0 + 0.5,
            Color32::from_black_alpha(36),
        );
    }
    let (knob_fill, knob_stroke) = if !enabled {
        (BORDER(), BORDER())
    } else {
        (
            mix(TEXT_SECONDARY(), METAL_INK(), progress),
            mix(BORDER_STRONG(), METAL_INK(), progress),
        )
    };
    painter.circle(
        knob_center,
        knob_d / 2.0,
        knob_fill,
        Stroke::new(1.0, knob_stroke),
    );
    if focused {
        focus_ring(painter, rect, track_radius);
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
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, on, label));
    response
}

/// Segmented `Light · Dark · System` appearance switch (40px tall, full sidebar
/// width). The selected segment is a brushed-silver tab with dark ink. Each
/// segment is a focusable radio button with its own accessible name.
pub fn theme_switch(ui: &mut Ui, current: ThemeMode) -> Option<ThemeMode> {
    let width = ui.available_width();
    let height = CONTROL_HEIGHT;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter().clone();
    let radius = RADIUS_BUTTON;
    painter.rect(
        rect,
        CornerRadius::same(radius),
        CODE_BG(),
        Stroke::new(1.0, BORDER()),
        StrokeKind::Inside,
    );
    let seg_w = rect.width() / ThemeMode::ALL.len() as f32;
    let chip_radius = RADIUS_SM;
    let mut chosen = None;
    for (index, mode) in ThemeMode::ALL.iter().copied().enumerate() {
        let seg = Rect::from_min_max(
            pos2(rect.left() + seg_w * index as f32, rect.top()),
            pos2(rect.left() + seg_w * (index as f32 + 1.0), rect.bottom()),
        );
        let hit = Rect::from_min_max(
            pos2(seg.left() + SPACE_1, seg.top() + SPACE_1),
            pos2(seg.right() - SPACE_1, seg.bottom() - SPACE_1),
        );
        let response = ui
            .interact(
                hit,
                ui.scope_id().with(("theme-segment", mode.as_str())),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        let selected = mode == current;
        let hovered = response.hovered();
        let focused = response.has_focus();
        let selected_t = motion::progress(
            ui.ctx(),
            response.id.with("theme-select"),
            selected,
            MOTION_FAST,
        );
        let hover_t = motion::progress(
            ui.ctx(),
            response.id.with("theme-hover"),
            hovered && !selected,
            MOTION_FAST,
        );
        if selected_t > 0.01 {
            let top = mix(CODE_BG(), METAL_TOP(), selected_t);
            let bottom = mix(CODE_BG(), METAL_BOTTOM(), selected_t);
            paint_vertical_gradient(&painter, hit, chip_radius, top, bottom);
            painter.rect_stroke(
                hit,
                CornerRadius::same(chip_radius),
                Stroke::new(1.0, mix(BORDER(), METAL_BORDER(), selected_t)),
                StrokeKind::Inside,
            );
        }
        if hover_t > 0.01 && selected_t < 0.99 {
            let hot = SURFACE_HOVER();
            painter.rect_filled(
                hit,
                CornerRadius::same(chip_radius),
                Color32::from_rgba_unmultiplied(
                    hot.r(),
                    hot.g(),
                    hot.b(),
                    (hover_t * (1.0 - selected_t) * 210.0).round() as u8,
                ),
            );
        }
        let idle_fg = mix(TEXT_SECONDARY(), TEXT(), hover_t);
        let fg = mix(idle_fg, METAL_INK(), selected_t);
        painter.text(
            hit.center(),
            Align2::CENTER_CENTER,
            mode.label(),
            strong(TYPE_CAPTION),
            fg,
        );
        if focused {
            focus_ring(&painter, hit, chip_radius);
        }
        if response.clicked()
            || (response.has_focus()
                && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)))
        {
            chosen = Some(mode);
        }
        response.widget_info(|| {
            WidgetInfo::selected(
                Role::RadioButton,
                true,
                selected,
                format!("{} theme", mode.label()),
            )
        });
    }
    chosen
}

/// Style the contents of combo-box and menu popups so egui's stock list
/// items read as part of the silver theme: recessed popup surface, 32px rows,
/// and a selected row in the soft silver-tinted selection colour with crisp
/// ink. Call at the top of every `show_ui` closure.
pub fn style_popup(ui: &mut Ui) {
    ui.spacing_mut().item_spacing = vec2(0.0, SPACE_1);
    ui.spacing_mut().button_padding = vec2(SPACE_3, SPACE_2);
    ui.spacing_mut().interact_size = vec2(CONTROL_HEIGHT, MENU_ROW_HEIGHT);
    let (bg, border, ink, selected_bg, selected_ink, hover_bg) = (
        CARD(),
        BORDER(),
        TEXT(),
        SURFACE_SELECTED(),
        ACCENT_INK(),
        SURFACE_HOVER(),
    );
    let visuals = ui.visuals_mut();
    visuals.override_text_color = Some(ink);
    visuals.selection.bg_fill = selected_bg;
    visuals.selection.stroke = Stroke::new(1.0, selected_ink);
    visuals.widgets.inactive.bg_fill = bg;
    visuals.widgets.inactive.weak_bg_fill = bg;
    visuals.widgets.inactive.bg_stroke = Stroke::new(0.0, Color32::TRANSPARENT);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(RADIUS_SM);
    visuals.widgets.hovered.bg_fill = hover_bg;
    visuals.widgets.hovered.weak_bg_fill = hover_bg;
    visuals.widgets.hovered.bg_stroke = Stroke::new(0.0, Color32::TRANSPARENT);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(RADIUS_SM);
    visuals.widgets.active.bg_fill = selected_bg;
    visuals.widgets.active.weak_bg_fill = selected_bg;
    visuals.widgets.active.bg_stroke = Stroke::new(0.0, Color32::TRANSPARENT);
    visuals.widgets.active.corner_radius = CornerRadius::same(RADIUS_SM);
    let _ = border;
}

/// Style an egui-native input (DragValue, TextEdit) to match the dark,
/// 40px-tall recessed wells used by the custom controls. Call inside a
/// `ui.scope` around the widget.
pub fn style_input(ui: &mut Ui) {
    ui.spacing_mut().interact_size = vec2(64.0, CONTROL_HEIGHT);
    ui.spacing_mut().button_padding = vec2(SPACE_3, SPACE_2);
    let radius = CornerRadius::same(RADIUS_BUTTON);
    let visuals = ui.visuals_mut();
    visuals.extreme_bg_color = CODE_BG();
    visuals.widgets.inactive.bg_fill = CODE_BG();
    visuals.widgets.inactive.weak_bg_fill = CODE_BG();
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_STRONG());
    visuals.widgets.inactive.corner_radius = radius;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT());
    visuals.widgets.hovered.bg_fill = SURFACE_HOVER();
    visuals.widgets.hovered.weak_bg_fill = SURFACE_HOVER();
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT());
    visuals.widgets.hovered.corner_radius = radius;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT());
    visuals.widgets.active.bg_fill = SURFACE_ACTIVE();
    visuals.widgets.active.weak_bg_fill = SURFACE_ACTIVE();
    visuals.widgets.active.bg_stroke = Stroke::new(1.5, ACCENT_INK());
    visuals.widgets.active.corner_radius = radius;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, TEXT());
    visuals.widgets.open.bg_fill = CODE_BG();
    visuals.widgets.open.weak_bg_fill = CODE_BG();
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, ACCENT());
    visuals.widgets.open.corner_radius = radius;
    visuals.selection.bg_fill = SURFACE_SELECTED();
    visuals.selection.stroke = Stroke::new(1.0, ACCENT_INK());
}

/// A compact 24px tag such as "Active", "Modified", or "Restore".
pub fn chip(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) -> Response {
    let font = strong(TYPE_CAPTION);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
    let size = vec2((galley.size().x + SPACE_4).ceil(), 24.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    let radius = RADIUS_CHIP;
    let border = mix(bg, fg, 0.32);
    painter.rect(
        rect,
        CornerRadius::same(radius),
        bg,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    painter.galley(
        pos2(rect.left() + SPACE_2, rect.center().y - galley.size().y / 2.0),
        galley,
        fg,
    );
    response
}

/// Inline 24px chip with a leading 16px icon (e.g. a lock on a gated control).
pub fn chip_with_icon(ui: &mut Ui, icon: Icon, text: &str, fg: Color32, bg: Color32) -> Response {
    let font = strong(TYPE_CAPTION);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
    let size = vec2((galley.size().x + SPACE_8 + SPACE_4).ceil(), 24.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    let radius = RADIUS_CHIP;
    let border = mix(bg, fg, 0.32);
    painter.rect(
        rect,
        CornerRadius::same(radius),
        bg,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let icon_rect = Rect::from_center_size(
        pos2(rect.left() + SPACE_2 + icons::ICON_SIZE / 2.0, rect.center().y),
        vec2(icons::ICON_SIZE, icons::ICON_SIZE),
    );
    icons::paint_sized(painter, icon, icon_rect, fg);
    painter.galley(
        pos2(
            rect.left() + SPACE_2 + icons::ICON_SIZE + SPACE_1,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        fg,
    );
    response
}

/// A 24px instrument stamp used for kind marks ("AUTO", "MANUAL", "FILE"),
/// state markers ("ON MOUSE", "PENDING"), and applied toasts.
pub fn stamp(ui: &mut Ui, text: &str, fg: Color32, border: Color32, fill: Color32) -> Response {
    let font = mono(TYPE_CAPTION);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
    let size = vec2((galley.size().x + SPACE_4).ceil(), 24.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(RADIUS_CHIP),
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    painter.galley(
        pos2(rect.left() + SPACE_2, rect.center().y - galley.size().y / 2.0),
        galley,
        fg,
    );
    response
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalloutKind {
    Info,
    Accent,
    Success,
    Warning,
    Error,
}

impl CalloutKind {
    /// (background, border, accent ink, icon). Informational and warning
    /// notes use the neutral graphite/silver treatment; only success and
    /// error carry a status colour.
    pub fn colors(self) -> (Color32, Color32, Color32, Icon) {
        match self {
            CalloutKind::Info => (
                SURFACE(),
                BORDER(),
                ACCENT_INK(),
                Icon::Info,
            ),
            CalloutKind::Accent => (
                ACCENT_SOFT(),
                mix(ACCENT_SOFT(), ACCENT_INK(), 0.28),
                ACCENT_INK(),
                Icon::Info,
            ),
            CalloutKind::Success => (
                SUCCESS_SOFT(),
                mix(SUCCESS_SOFT(), SUCCESS(), 0.30),
                SUCCESS(),
                Icon::Check,
            ),
            CalloutKind::Warning => (
                ACCENT_SOFT(),
                mix(ACCENT_SOFT(), ACCENT_INK(), 0.28),
                ACCENT_INK(),
                Icon::Warning,
            ),
            CalloutKind::Error => (
                ERROR_SOFT(),
                mix(ERROR_SOFT(), ERROR(), 0.30),
                ERROR(),
                Icon::Error,
            ),
        }
    }
}

/// A flat note: soft surface, thin border, 4px accent rule on the left, a
/// 16px icon, semibold title and supporting copy. Equal 16px padding on all
/// sides.
pub fn callout(ui: &mut Ui, kind: CalloutKind, title: &str, message: &str) {
    let (bg, border, accent, icon) = kind.colors();
    let shown = Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(RADIUS_MD))
        .inner_margin(Margin::same(CARD_PADDING))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = SPACE_3;
                let (icon_rect, _) =
                    ui.allocate_exact_size(vec2(icons::ICON_SIZE, 24.0), Sense::hover());
                let icon_box = Rect::from_center_size(
                    pos2(icon_rect.center().x, icon_rect.top() + 10.0),
                    vec2(icons::ICON_SIZE, icons::ICON_SIZE),
                );
                icons::paint_sized(ui.painter(), icon, icon_box, accent);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = SPACE_1;
                    if !title.is_empty() {
                        ui.label(RichText::new(title).font(strong(TYPE_BODY)).color(accent));
                    }
                    if !message.is_empty() {
                        ui.add(
                            Label::new(RichText::new(message).font(body(TYPE_BODY)).color(TEXT()))
                                .wrap(),
                        );
                    }
                });
            });
        });
    let rect = shown.response.rect;
    let bar = Rect::from_min_max(
        pos2(rect.left() + 1.0, rect.top() + 1.0),
        pos2(rect.left() + 5.0, rect.bottom() - 1.0),
    );
    ui.painter().rect_filled(
        bar,
        CornerRadius {
            nw: RADIUS_MD.saturating_sub(1),
            sw: RADIUS_MD.saturating_sub(1),
            ne: 0,
            se: 0,
        },
        accent,
    );
}

/// Section header: 12px uppercase semibold eyebrow with a 4×16 silver tick,
/// optional right-aligned 12px caption inside the padded edge, and a quiet
/// hairline underneath.
pub fn section_header(ui: &mut Ui, title: &str, caption: Option<&str>) {
    let full_width = ui.available_width();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = SPACE_2;
        let (tick, _) = ui.allocate_exact_size(vec2(4.0, SPACE_4), Sense::hover());
        ui.painter().rect_filled(tick, CornerRadius::same(2), ACCENT());
        ui.label(
            RichText::new(title.to_uppercase())
                .font(strong(TYPE_CAPTION))
                .color(TEXT()),
        );
        if let Some(caption) = caption {
            let left_used = ui.cursor().left() - ui.max_rect().left();
            let caption_max = (full_width - left_used - SPACE_4).max(80.0);
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(0.0);
                ui.allocate_ui_with_layout(
                    vec2(caption_max, 24.0),
                    Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.add(
                            Label::new(
                                RichText::new(caption)
                                    .font(body(TYPE_CAPTION))
                                    .color(TEXT_MUTED()),
                            )
                            .truncate(),
                        );
                    },
                );
            });
        }
    });
    ui.add_space(SPACE_2);
    hairline(ui);
}

/// Standard raised card surface for a single entry. Never nest two of these.
pub fn row_frame() -> Frame {
    Frame::new()
        .fill(CARD())
        .stroke(Stroke::new(1.0, BORDER()))
        .corner_radius(CornerRadius::same(RADIUS_CARD))
        .inner_margin(Margin::same(CARD_PADDING))
        .shadow(SHADOW_CARD())
}

/// A selectable list row used for polling rate and debounce choices.
///
/// `marker` is an optional stamp on the right (for example `ON MOUSE` or
/// `PENDING`). Rows sit flush in a list: `first` rounds the top corners and
/// `last` rounds the bottom. Every row is 72px tall.
pub fn select_row(
    ui: &mut Ui,
    selected: bool,
    title: &str,
    subtitle: &str,
    a11y_label: &str,
    marker: Option<&str>,
    first: bool,
    last: bool,
) -> Response {
    let enabled = ui.is_enabled();
    let full_width = ui.available_width();
    let height = 72.0;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(vec2(full_width, height), sense);

    let hovered = enabled && response.hovered();
    let focused = enabled && response.has_focus();
    let hover_t = motion::progress(ui.ctx(), response.id.with("row-hover"), hovered, MOTION_FAST);
    let select_t = motion::progress(
        ui.ctx(),
        response.id.with("row-select"),
        selected,
        MOTION_FAST,
    );

    let idle = if enabled { CARD() } else { mix(PANEL(), CARD(), 0.4) };
    let fill = if selected {
        mix(idle, SURFACE_SELECTED(), select_t)
    } else {
        mix(idle, SURFACE_HOVER(), hover_t)
    };
    let radius = CornerRadius {
        nw: if first { RADIUS_CARD } else { 0 },
        ne: if first { RADIUS_CARD } else { 0 },
        sw: if last { RADIUS_CARD } else { 0 },
        se: if last { RADIUS_CARD } else { 0 },
    };
    let border = if !enabled {
        BORDER()
    } else if focused {
        ACCENT_INK()
    } else if selected {
        mix(BORDER(), ACCENT(), select_t * 0.72)
    } else {
        mix(BORDER(), BORDER_STRONG(), hover_t)
    };

    let painter = ui.painter();
    let selected_steady = enabled && selected;
    painter.rect(
        rect,
        radius,
        fill,
        Stroke::new(if focused || selected_steady { 2.0 } else { 1.0 }, border),
        StrokeKind::Inside,
    );
    if focused {
        let ring = rect.shrink(2.0);
        painter.rect_stroke(
            ring,
            CornerRadius::same(RADIUS_CARD.saturating_sub(2)),
            Stroke::new(2.0, ACCENT_INK()),
            StrokeKind::Inside,
        );
    }
    if enabled && select_t > 0.01 {
        let left_rule = Rect::from_min_max(
            pos2(rect.left() + 1.0, rect.top() + SPACE_2),
            pos2(rect.left() + 5.0, rect.bottom() - SPACE_2),
        );
        painter.rect_filled(
            left_rule,
            CornerRadius::same(2),
            Color32::from_rgba_unmultiplied(
                ACCENT().r(),
                ACCENT().g(),
                ACCENT().b(),
                (select_t * 255.0).round() as u8,
            ),
        );
    }

    // Instrument radio mark: recessed 8px-radius ring with a silver dot.
    let mark = pos2(rect.left() + SPACE_8, rect.center().y);
    let mark_ring = if !enabled {
        BORDER()
    } else if selected {
        mix(BORDER_STRONG(), ACCENT(), select_t)
    } else {
        mix(BORDER_STRONG(), ACCENT(), hover_t * 0.6)
    };
    painter.circle(
        mark,
        8.0,
        if enabled { CARD() } else { PANEL() },
        Stroke::new(2.0, mark_ring),
    );
    if select_t > 0.01 && enabled {
        painter.circle_filled(mark, 4.0 * select_t, ACCENT());
    }

    // Optional 24px stamp at the right edge.
    let mut right_limit = rect.right() - SPACE_4;
    if let Some(marker) = marker {
        let font = mono(TYPE_CAPTION);
        let galley = painter.layout_no_wrap(marker.to_owned(), font, TEXT_SECONDARY());
        let size = vec2((galley.size().x + SPACE_4).ceil(), 24.0);
        let stamp_rect = Rect::from_min_size(
            pos2(rect.right() - SPACE_4 - size.x, rect.center().y - size.y / 2.0),
            size,
        );
        painter.rect(
            stamp_rect,
            CornerRadius::same(RADIUS_CHIP),
            CARD(),
            Stroke::new(1.0, mix(BORDER(), TEXT_SECONDARY(), 0.5)),
            StrokeKind::Inside,
        );
        painter.galley(
            pos2(stamp_rect.left() + SPACE_2, stamp_rect.center().y - galley.size().y / 2.0),
            galley,
            TEXT_SECONDARY(),
        );
        right_limit = stamp_rect.left() - SPACE_3;
    }

    let text_x = rect.left() + 56.0;
    let max_text_w = (right_limit - text_x).max(140.0);
    let title_color = if enabled { TEXT() } else { TEXT_DISABLED() };
    let sub_color = if enabled {
        TEXT_SECONDARY()
    } else {
        TEXT_DISABLED()
    };
    let title_galley = painter.layout_no_wrap(title.to_owned(), strong(TYPE_BODY), title_color);
    let sub_galley = painter.layout(subtitle.to_owned(), body(TYPE_CAPTION), sub_color, max_text_w);
    let title_h = title_galley.size().y;
    let block_h = title_h + SPACE_1 + sub_galley.size().y;
    let top = (rect.center().y - block_h / 2.0).max(rect.top() + SPACE_1);
    painter.galley(pos2(text_x, top), title_galley, title_color);
    painter.galley(pos2(text_x, top + title_h + SPACE_1), sub_galley, sub_color);

    if enabled {
        response = response.on_hover_cursor(CursorIcon::PointingHand);
        let activated = response.clicked()
            || (response.has_focus()
                && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)));
        if activated {
            response.mark_changed();
        }
    }
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, enabled, selected, a11y_label));
    response
}

/// Thin horizontal rule in the border colour.
pub fn hairline(ui: &mut Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0, BORDER());
}

/// Soft divider between regions. The accent stays reserved for active states.
pub fn accent_rule(ui: &mut Ui) {
    hairline(ui);
}

/// Map a pointer x position onto a stepped value in `min..=max`, clamped to
/// the track ends and snapped to the nearest `step` multiple from `min`.
fn snap_slider_value(x: f32, left: f32, right: f32, min: u32, max: u32, step: u32) -> u32 {
    let step = step.max(1);
    if max <= min {
        return min;
    }
    let span = (right - left).max(f32::EPSILON);
    let frac = ((x - left) / span).clamp(0.0, 1.0);
    let steps = ((max - min) / step).max(1);
    let idx = ((frac * steps as f32).round() as u32).min(steps);
    (min + idx * step).min(max)
}

/// A recessed 40px slider row with a thin track and a circular brushed-silver
/// thumb. It only ever produces `min + n * step` values.
///
/// Click or drag anywhere on the track to move the thumb; focus with a click
/// or Tab and use Left/Right/Up/Down (one step), Home, or End. Disabled
/// sliders show the true value position and accept no input. The caller
/// renders the numeric value beside the slider, so the track itself carries
/// no text.
pub fn step_slider(
    ui: &mut Ui,
    value: &mut u32,
    min: u32,
    max: u32,
    step: u32,
    enabled: bool,
    label: &str,
) -> Response {
    let step = step.max(1);
    let sense = if enabled {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (rect, mut response) =
        ui.allocate_exact_size(vec2(ui.available_width(), CONTROL_HEIGHT), sense);
    let left = rect.left() + SPACE_2;
    let right = (rect.right() - SPACE_2).max(left);
    let mut current = (*value).clamp(min, max);

    if enabled {
        if response.clicked() || response.dragged() {
            if let Some(pos) = response.interact_pointer_pos() {
                let snapped = snap_slider_value(pos.x, left, right, min, max, step);
                if snapped != current {
                    current = snapped;
                    *value = current;
                    response.mark_changed();
                }
            }
        }
        if response.clicked() {
            response.request_focus();
        }
        if response.has_focus() {
            let mut next = current;
            ui.input(|i| {
                if i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowDown) {
                    next = current.saturating_sub(step).max(min);
                }
                if i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::ArrowUp) {
                    next = current.saturating_add(step).min(max);
                }
                if i.key_pressed(Key::Home) {
                    next = min;
                }
                if i.key_pressed(Key::End) {
                    next = max;
                }
            });
            if next != current {
                current = next;
                *value = current;
                response.mark_changed();
            }
        }
    }

    let painter = ui.painter();
    let center_y = rect.center().y;
    let frac = if max > min {
        (current.saturating_sub(min) as f32 / (max - min) as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let handle_x = left + (right - left) * frac;
    let handle_center = pos2(handle_x, center_y);
    let hovered = enabled && response.hovered();
    let dragged = enabled && response.dragged();
    let focused = enabled && response.has_focus();
    let active_t = motion::progress(
        ui.ctx(),
        response.id.with("slider-hover"),
        hovered || dragged || focused,
        MOTION_FAST,
    );

    // Thin recessed capsule track.
    let track = Rect::from_min_max(pos2(left, center_y - 3.0), pos2(right, center_y + 3.0));
    let track_fill = if enabled {
        TRACK_BG()
    } else {
        mix(TRACK_BG(), CARD(), 0.45)
    };
    painter.rect_filled(track, CornerRadius::same(3), track_fill);
    let lip_inset = 3.0_f32.min(track.width() / 2.0);
    painter.line_segment(
        [
            pos2(track.left() + lip_inset, track.top() + 1.0),
            pos2(track.right() - lip_inset, track.top() + 1.0),
        ],
        Stroke::new(1.0, mix(track_fill, BLACK, 0.18)),
    );
    if handle_x > left + 0.5 {
        let fill_rect = Rect::from_min_max(
            pos2(left, center_y - 3.0),
            pos2(handle_x.max(left + 3.0), center_y + 3.0),
        );
        painter.rect_filled(
            fill_rect,
            CornerRadius::same(3),
            if enabled {
                mix(ACCENT(), ACCENT_HOVER(), active_t)
            } else {
                mix(TRACK_BG(), BORDER_STRONG(), 0.55)
            },
        );
    }

    // Circular brushed-silver thumb with a soft shadow and a clear focus ring.
    let thumb_r = 8.0;
    if enabled {
        painter.circle_filled(
            handle_center + vec2(0.0, 1.5),
            thumb_r + 0.5,
            Color32::from_black_alpha(34),
        );
        let top = mix(METAL_TOP(), METAL_HOVER_TOP(), active_t);
        let bottom = mix(METAL_BOTTOM(), METAL_HOVER_BOTTOM(), active_t);
        paint_metal_disc(painter, handle_center, thumb_r, top, bottom);
        painter.circle_stroke(
            handle_center,
            thumb_r,
            Stroke::new(
                1.6,
                mix(METAL_BORDER(), METAL_HOVER_BORDER(), active_t),
            ),
        );
    } else {
        painter.circle(
            handle_center,
            thumb_r,
            mix(PANEL(), CARD(), 0.5),
            Stroke::new(1.6, BORDER()),
        );
    }
    if focused {
        painter.circle_stroke(handle_center, 12.0, Stroke::new(2.0, ACCENT_INK()));
    }

    if enabled {
        response = response.on_hover_cursor(CursorIcon::ResizeHorizontal);
    }
    let final_value = current;
    response.widget_info(|| WidgetInfo::slider(enabled, final_value as f64, label));
    // egui's WidgetInfo::slider carries only the value; expose the real bounds
    // and step so UI Automation / screen readers report the range correctly.
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_min_numeric_value(min as f64);
        node.set_max_numeric_value(max as f64);
        node.set_numeric_value_step(step as f64);
    });
    response
}

/// A small "was" value with a strike through it, drawn in whatever label row
/// the caller provides. Returns the response of an inline label.
pub fn strike_label(ui: &mut Ui, text: &str, color: Color32) -> Response {
    let font = mono(TYPE_CAPTION);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let size = galley.size();
    let (rect, response) =
        ui.allocate_exact_size(vec2(size.x + SPACE_1, size.y.max(24.0)), Sense::hover());
    let y = rect.center().y;
    ui.painter().galley(
        pos2(rect.left() + 2.0, y - galley.size().y / 2.0),
        galley,
        color,
    );
    ui.painter().line_segment(
        [pos2(rect.left(), y), pos2(rect.right(), y)],
        Stroke::new(1.4, mix(color, TEXT(), 0.25)),
    );
    response
}

/// The 16px arrow glyph used between a struck old value and the new value.
pub fn redline_arrow(ui: &mut Ui) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(vec2(icons::ICON_SIZE, 24.0), Sense::hover());
    icons::paint_sized(ui.painter(), Icon::ArrowRight, rect, ACCENT_INK());
    response
}

/// Register crop marks at the four corners of a rect. Used sparingly on empty
/// or disconnected states.
pub fn corner_ticks(painter: &egui::Painter, rect: Rect, color: Color32) {
    let len = 8.0;
    let stroke = Stroke::new(1.0, color);
    for (corner, dx, dy) in [
        (rect.left_top(), 1.0, 1.0),
        (rect.right_top(), -1.0, 1.0),
        (rect.left_bottom(), 1.0, -1.0),
        (rect.right_bottom(), -1.0, -1.0),
    ] {
        painter.line_segment([corner, corner + vec2(dx * len, 0.0)], stroke);
        painter.line_segment([corner, corner + vec2(0.0, dy * len)], stroke);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slider_snaps_to_step_and_clamps() {
        assert_eq!(snap_slider_value(-5.0, 0.0, 100.0, 400, 500, 50), 400);
        assert_eq!(snap_slider_value(150.0, 0.0, 100.0, 400, 500, 50), 500);
        assert_eq!(snap_slider_value(10.0, 0.0, 100.0, 400, 500, 50), 400);
        assert_eq!(snap_slider_value(40.0, 0.0, 100.0, 400, 500, 50), 450);
        assert_eq!(snap_slider_value(50.0, 0.0, 100.0, 400, 500, 50), 450);
        assert_eq!(snap_slider_value(100.0, 0.0, 100.0, 400, 500, 50), 500);
    }
}
