//! Contract tests for the brushed-silver themes: pinned dark graphite and
//! satin light tokens, metal gradient ramp, legibility in both themes, barely
//! visible grain, layer separation, type scale, control height, theme
//! preference persistence, live switching, and motion.

use egui::Color32;
use m725_gui::icons;
use m725_gui::theme::{self, *};

fn luminance_key(color: Color32) -> f32 {
    // With pure black as the reference, higher contrast means higher luminance.
    contrast_ratio(color, BLACK)
}

fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb(
        ((hex >> 16) & 0xFF) as u8,
        ((hex >> 8) & 0xFF) as u8,
        (hex & 0xFF) as u8,
    )
}

#[test]
fn light_palette_keeps_the_pinned_satin_tokens() {
    assert_eq!(LIGHT.bg, rgb(0xEDEFF2));
    assert_eq!(LIGHT.bg_top, rgb(0xF4F5F7));
    assert_eq!(LIGHT.bg_bottom, rgb(0xE6E8EC));
    assert_eq!(LIGHT.panel, rgb(0xF2F3F6));
    assert_eq!(LIGHT.card, rgb(0xFFFFFF));
    assert_eq!(LIGHT.border, rgb(0xCDD1D8));
    assert_eq!(LIGHT.text, rgb(0x181A1D));
    assert_eq!(LIGHT.text_secondary, rgb(0x4D535C));
    assert_eq!(LIGHT.accent, rgb(0x5C6470));
    assert_eq!(LIGHT.accent_fill, rgb(0xBFC4CC));
    assert_eq!(LIGHT.accent_soft, rgb(0xDDE2E8));
    assert_eq!(LIGHT.on_accent, rgb(0x141518));
    assert_eq!(LIGHT.surface_selected, rgb(0xDDE2E8));
    assert_eq!(LIGHT.highlight, Color32::from_rgba_unmultiplied(255, 255, 255, 235));
    assert!((1..=12).contains(&LIGHT.grain_tint.a()), "light grain is faint but present");
}

#[test]
fn dark_palette_keeps_the_pinned_brushed_graphite_tokens() {
    assert_eq!(DARK.bg, rgb(0x101113));
    assert_eq!(DARK.bg_top, rgb(0x131518));
    assert_eq!(DARK.bg_bottom, rgb(0x0D0E10));
    assert_eq!(DARK.panel, rgb(0x181A1D));
    assert_eq!(DARK.sidebar, rgb(0x181A1D));
    assert_eq!(DARK.card, rgb(0x202327));
    assert_eq!(DARK.border, rgb(0x34383D));
    assert_eq!(DARK.text, rgb(0xE5E7EB));
    assert_eq!(DARK.text_secondary, rgb(0x92979F));
    assert_eq!(DARK.accent, rgb(0xBFC4CC));
    assert_eq!(DARK.accent_ink, rgb(0xD4D8DE));
    assert_eq!(DARK.accent_soft, rgb(0x242930));
    // Brushed-silver action surface: #D4D8DE -> #BFC4CC with #141518 ink.
    assert_eq!(DARK.accent_fill, rgb(0xBFC4CC));
    assert_eq!(DARK.on_accent, rgb(0x141518));
    // 1px top highlight: white at 8% opacity.
    assert_eq!(DARK.highlight.to_srgba_unmultiplied(), [255, 255, 255, 20]);
    let highlight = f32::from(DARK.highlight.a()) / 255.0;
    assert!(
        (0.07..=0.09).contains(&highlight),
        "dark top highlight {highlight:.3} is about 8% white"
    );
    assert!((1..=12).contains(&DARK.grain_tint.a()), "dark grain is faint but present");
    // The dark surfaces are deep neutral graphite, neither crushed nor washed out.
    for surface in [
        DARK.bg_top,
        DARK.bg_bottom,
        DARK.panel,
        DARK.card,
        DARK.border,
        DARK.code_bg,
    ] {
        assert!(surface.r() >= 0x0D, "graphite surface {surface:?} avoids crushed black");
        assert!(surface.r() <= 0x38, "graphite surface {surface:?} stays deep");
        assert!(
            surface.r() == surface.g() || surface.r() <= surface.b(),
            "graphite surface {surface:?} stays neutral-cool, not warm"
        );
    }
    assert!(luminance_key(DARK.card) > luminance_key(DARK.panel));
    assert!(luminance_key(DARK.panel) > luminance_key(DARK.bg_top));
}

#[test]
fn both_themes_share_the_brushed_silver_action_ramp() {
    for (name, p) in [("light", LIGHT), ("dark", DARK)] {
        // Specified silver surface: #C9CDD4 -> #9298A2 family, quiet satin
        // rather than chrome, with dark ink.
        assert_eq!(p.metal_top, rgb(0xD4D8DE), "{name}: metal top");
        assert_eq!(p.metal_bottom, rgb(0xBFC4CC), "{name}: metal bottom");
        assert_eq!(p.metal_ink, rgb(0x141518), "{name}: metal ink");
        assert!(luminance_key(p.metal_top) > luminance_key(p.metal_bottom));
        assert_eq!(p.accent_fill, p.metal_bottom);
        for (stop, color) in [
            ("top", p.metal_top),
            ("bottom", p.metal_bottom),
            ("hover top", p.metal_hover_top),
            ("hover bottom", p.metal_hover_bottom),
            ("pressed top", p.metal_active_top),
            ("pressed bottom", p.metal_active_bottom),
        ] {
            let ratio = contrast_ratio(p.metal_ink, color);
            assert!(
                ratio >= 7.0,
                "{name}: metal ink on {stop}: contrast {ratio:.2} < 7.0"
            );
        }
        for (stop, color) in [
            ("border", p.metal_border),
            ("hover border", p.metal_hover_border),
            ("pressed border", p.metal_active_border),
        ] {
            let ratio = contrast_ratio(color, p.card);
            assert!(ratio >= 1.6, "{name}: metal {stop} separates from the card: {ratio:.2}");
        }
    }
    assert_eq!(LIGHT.metal_top, DARK.metal_top);
    assert_eq!(LIGHT.metal_bottom, DARK.metal_bottom);
}

#[test]
fn body_and_supporting_text_meet_wcag_aa_in_both_themes() {
    for (theme, p) in [("light", LIGHT), ("dark", DARK)] {
        let mut pairs: Vec<(&str, Color32, Color32, f32)> = vec![
            ("primary text on top gradient", p.text, p.bg_top, 7.0),
            ("primary text on bottom gradient", p.text, p.bg_bottom, 7.0),
            ("primary text on panel", p.text, p.panel, 7.0),
            ("primary text on card", p.text, p.card, 7.0),
            ("primary text on hovered control", p.text, p.surface_hover, 7.0),
            ("primary text on pressed control", p.text, p.surface_active, 7.0),
            ("primary text on selected wash", p.text, p.surface_selected, 7.0),
            ("primary text on well", p.text, p.code_bg, 7.0),
            ("secondary text on top gradient", p.text_secondary, p.bg_top, 4.5),
            ("secondary text on panel", p.text_secondary, p.panel, 4.5),
            ("secondary text on card", p.text_secondary, p.card, 4.5),
            ("secondary text on hovered control", p.text_secondary, p.surface_hover, 4.5),
            ("secondary text on pressed control", p.text_secondary, p.surface_active, 4.5),
            ("secondary text on selected wash", p.text_secondary, p.surface_selected, 4.5),
            ("secondary text on well", p.text_secondary, p.code_bg, 4.5),
            ("quiet text on top gradient", p.text_muted, p.bg_top, 4.5),
            ("quiet text on bottom gradient", p.text_muted, p.bg_bottom, 4.5),
            ("quiet text on panel", p.text_muted, p.panel, 4.5),
            ("quiet text on card", p.text_muted, p.card, 4.5),
            ("quiet text on hovered control", p.text_muted, p.surface_hover, 4.5),
            ("quiet text on pressed control", p.text_muted, p.surface_active, 4.5),
            ("quiet text on selected wash", p.text_muted, p.surface_selected, 4.5),
            ("quiet text on accent wash", p.text_muted, p.accent_soft, 4.5),
            ("quiet text on well", p.text_muted, p.code_bg, 4.5),
            ("quiet text on bottom gradient", p.text_muted, p.bg_bottom, 4.5),
            ("accent text on top gradient", p.accent_ink, p.bg_top, 4.5),
            ("accent text on bottom gradient", p.accent_ink, p.bg_bottom, 4.5),
            ("accent text on panel", p.accent_ink, p.panel, 4.5),
            ("accent text on card", p.accent_ink, p.card, 4.5),
            ("accent text on hovered control", p.accent_ink, p.surface_hover, 4.5),
            ("accent text on selected wash", p.accent_ink, p.accent_soft, 4.5),
            ("accent text on pressed control", p.accent_ink, p.surface_active, 4.5),
            ("button label on accent fill", p.on_accent, p.accent_fill, 4.5),
            ("button label on accent fill hover", p.on_accent, p.accent_fill_hover, 4.5),
            ("button label on accent fill pressed", p.on_accent, p.accent_fill_active, 4.5),
            ("primary text on accent wash", p.text, p.accent_soft, 7.0),
            ("secondary text on accent wash", p.text_secondary, p.accent_soft, 4.5),
            ("button label on metal top", p.metal_ink, p.metal_top, 7.0),
            ("button label on metal bottom", p.metal_ink, p.metal_bottom, 7.0),
            ("success on soft success", p.success, p.success_soft, 4.5),
            ("warning on soft warning", p.warning, p.warning_soft, 4.5),
            ("error on soft error", p.error, p.error_soft, 4.5),
            ("info on soft info", p.steel, p.steel_soft, 4.5),
            ("error on card", p.error, p.card, 4.5),
            ("warning on card", p.warning, p.card, 4.5),
            ("success on card", p.success, p.card, 4.5),
            ("info on card", p.steel, p.card, 4.5),
            ("error on panel", p.error, p.panel, 4.5),
            ("warning on panel", p.warning, p.panel, 4.5),
        ];
        if theme == "dark" {
            // The dark secondary tone also clears the gradient's bottom edge.
            pairs.push(("secondary text on bottom gradient", p.text_secondary, p.bg_bottom, 4.5));
        } else {
            pairs.push(("secondary text on bottom gradient", p.text_secondary, p.bg_bottom, 4.5));
        }
        // Selected-row and primary-action surfaces carry text in both themes.
        pairs.extend([
            ("primary text on selected row", p.text, p.surface_selected, 7.0),
            ("secondary text on selected row", p.text_secondary, p.surface_selected, 4.5),
            ("button label on accent fill", p.on_accent, p.accent_fill, 4.5),
        ]);
        for (name, fg, bg, minimum) in pairs {
            let ratio = contrast_ratio(fg, bg);
            assert!(
                ratio >= minimum,
                "{theme}: {name}: contrast {ratio:.2} < {minimum} (fg {fg:?}, bg {bg:?})"
            );
        }
    }
}

#[test]
fn interactive_boundaries_and_focus_rings_meet_non_text_contrast_in_both_themes() {
    for (theme, p) in [("light", LIGHT), ("dark", DARK)] {
        for (name, a, b) in [
            ("control border on card", p.border_strong, p.card),
            ("control border on panel", p.border_strong, p.panel),
            ("control border on top gradient", p.border_strong, p.bg_top),
            ("control border on well", p.border_strong, p.code_bg),
            ("accent active mark on card", p.accent, p.card),
            ("accent active mark on panel", p.accent, p.panel),
            ("accent active mark on hovered control", p.accent, p.surface_hover),
            ("accent active mark on selected wash", p.accent, p.accent_soft),
            ("focus ring on card", p.accent_ink, p.card),
            ("focus ring on panel", p.accent_ink, p.panel),
            ("focus ring on top gradient", p.accent_ink, p.bg_top),
            ("focus ring on bottom gradient", p.accent_ink, p.bg_bottom),
            ("focus ring on hovered control", p.accent_ink, p.surface_hover),
            ("focus ring on selected wash", p.accent_ink, p.accent_soft),
            ("focus ring on pressed control", p.accent_ink, p.surface_active),
            ("metal border on card", p.metal_border, p.card),
            ("metal border on panel", p.metal_border, p.panel),
            ("metal border on hovered control", p.metal_border, p.surface_hover),
        ] {
            let ratio = contrast_ratio(a, b);
            assert!(
                ratio >= 3.0,
                "{theme}: {name}: contrast {ratio:.2} < 3.0 (a {a:?}, b {b:?})"
            );
        }
        // Disabled labels are exempt from WCAG's 4.5:1 rule, but they stay
        // clearly readable and visibly quieter than secondary text.
        for (name, bg) in [
            ("panel", p.panel),
            ("card", p.card),
            ("pressed control", p.surface_active),
            ("well", p.code_bg),
        ] {
            let ratio = contrast_ratio(p.text_disabled, bg);
            assert!(
                ratio >= 3.0,
                "{theme}: disabled text on {name}: contrast {ratio:.2} < 3.0 (fg {:?}, bg {bg:?})",
                p.text_disabled
            );
        }
        assert!(
            contrast_ratio(p.text_disabled, p.panel) < contrast_ratio(p.text_secondary, p.panel),
            "{theme}: disabled text is quieter than secondary text"
        );
    }
}

#[test]
fn dark_layers_separate_by_lightness_and_soft_shadows() {
    assert!(luminance_key(DARK.card) > luminance_key(DARK.panel));
    assert!(luminance_key(DARK.panel) > luminance_key(DARK.bg_top));
    assert!(luminance_key(DARK.bg_top) > luminance_key(DARK.bg_bottom));
    assert!(luminance_key(DARK.surface_hover) > luminance_key(DARK.card));
    assert!(luminance_key(DARK.surface_active) < luminance_key(DARK.panel));
    assert!(luminance_key(DARK.code_bg) < luminance_key(DARK.panel));
    assert!(luminance_key(DARK.track_bg) < luminance_key(DARK.card));
    // Ambient shadows stay soft: modest offsets, bounded blur and no bloom.
    for (name, p) in [("light", LIGHT), ("dark", DARK)] {
        for (kind, s) in [
            ("card", p.shadow_card),
            ("raised", p.shadow_raised),
            ("button", p.shadow_button),
            ("primary", p.shadow_primary),
            ("mark", p.shadow_mark),
        ] {
            assert!(s.blur <= 24, "{name}: {kind} shadow blur {} stays soft", s.blur);
            assert!(s.offset[1] <= 8, "{name}: {kind} shadow offset stays small");
            assert_eq!(s.spread, 0, "{name}: {kind} shadow has no spread");
            assert!(s.color.a() >= 8, "{name}: {kind} shadow is present");
        }
    }
    assert!(
        DARK.shadow_card.color.a() > LIGHT.shadow_card.color.a(),
        "dark cards carry a heavier anchor shadow than light cards"
    );
    assert!(
        DARK.shadow_primary.color.a() > LIGHT.shadow_primary.color.a(),
        "dark primary buttons carry a heavier anchor shadow"
    );
    assert!(
        DARK.shadow_modal.blur <= 48 && LIGHT.shadow_modal.blur <= 40,
        "modal shadows stay bounded"
    );
}

#[test]
fn contrast_math_matches_known_anchors() {
    assert!((contrast_ratio(WHITE, BLACK) - 21.0).abs() < 0.01);
    assert!((contrast_ratio(WHITE, WHITE) - 1.0).abs() < 0.001);
    assert!(contrast_ratio(LIGHT.text, LIGHT.bg_top) > contrast_ratio(LIGHT.text_muted, LIGHT.bg_top));
    assert!(contrast_ratio(DARK.text, DARK.bg_top) > contrast_ratio(DARK.text_muted, DARK.bg_top));
}

#[test]
fn spacing_and_radii_follow_the_grid() {
    // The only spacing steps: 4 / 8 / 12 / 16 / 24 / 32.
    assert_eq!(SPACE_1, 4.0);
    assert_eq!(SPACE_2, 8.0);
    assert_eq!(SPACE_3, 12.0);
    assert_eq!(SPACE_4, 16.0);
    assert_eq!(SPACE_6, 24.0);
    assert_eq!(SPACE_8, 32.0);
    // Soft physical corners, 8-16px.
    assert_eq!(RADIUS_SM, 8);
    assert_eq!(RADIUS_MD, 10);
    assert_eq!(RADIUS_LG, 16);
    assert_eq!(RADIUS_CARD, 12);
    assert_eq!(RADIUS_BUTTON, 10);
    assert_eq!(RADIUS_CHIP, 8);
    // One control height, on the 8px grid.
    assert_eq!(CONTROL_HEIGHT, 40.0);
    assert_eq!(CONTROL_HEIGHT % 8.0, 0.0);
    assert_eq!(CARD_PADDING, 16);
    assert_eq!(icons::ICON_SIZE, 16.0);
    assert!(icons::ICON_STROKE > 1.4 && icons::ICON_STROKE < 1.8);
    // Three text sizes, nothing else.
    assert_eq!((TYPE_TITLE, TYPE_BODY, TYPE_CAPTION), (24.0, 14.0, 12.0));
    for size in [TYPE_TITLE, TYPE_BODY, TYPE_CAPTION] {
        assert_eq!(size % 2.0, 0.0, "type sizes sit on the even pixel grid");
    }
}

#[test]
fn type_scale_has_three_styles_and_sizes() {
    let ctx = egui::Context::default();
    theme::init(&ctx);
    let style = ctx.style_of(egui::Theme::Dark);
    assert_eq!(style.text_styles[&egui::TextStyle::Heading].size, TYPE_TITLE);
    assert_eq!(style.text_styles[&egui::TextStyle::Body].size, TYPE_BODY);
    assert_eq!(style.text_styles[&egui::TextStyle::Button].size, TYPE_BODY);
    assert_eq!(style.text_styles[&egui::TextStyle::Small].size, TYPE_CAPTION);
    assert_eq!(style.text_styles[&egui::TextStyle::Monospace].size, TYPE_CAPTION);
    let mut sizes: Vec<u32> = style
        .text_styles
        .values()
        .map(|f| (f.size * 10.0).round() as u32)
        .collect();
    sizes.sort_unstable();
    sizes.dedup();
    assert_eq!(sizes, vec![120, 140, 240], "exactly three text sizes exist");
    let mut families: Vec<String> = style
        .text_styles
        .values()
        .map(|f| format!("{:?}", f.family))
        .collect();
    families.sort();
    families.dedup();
    // Content is only ever semibold, regular or monospace — two weights.
    assert!(!families.iter().any(|f| f.contains("bold") && !f.contains("semibold")));
    assert_eq!(style.spacing.interact_size.y, CONTROL_HEIGHT);
}

#[test]
fn grain_tile_is_static_tileable_and_disabled_in_both_themes() {
    let first = grain_pixels();
    let second = grain_pixels();
    assert_eq!(first.len(), GRAIN_TILE * GRAIN_TILE);
    assert_eq!(first, second, "the grain tile must be generated once");
    assert!(first.iter().all(|p| p.a() == 255));
    let dark = first.iter().filter(|p| p.r() < 90).count();
    let light = first.iter().filter(|p| p.r() > 165).count();
    assert!(dark > 1000 && light > 1000, "grain has both dark and light specks");
    for (theme, p) in [("light", LIGHT), ("dark", DARK)] {
        let alpha = p.grain_tint.a();
        assert!(
            (1..=12).contains(&alpha),
            "{theme}: grain overlay stays barely visible (alpha {alpha} of 255)"
        );
    }
}

#[test]
fn mono_family_uses_a_true_monospace_font_id() {
    for size in [TYPE_CAPTION, TYPE_BODY, TYPE_TITLE] {
        let font = mono(size);
        assert_eq!(font.size, size);
        assert_eq!(font.family, egui::FontFamily::Monospace);
    }
}

#[test]
fn display_and_strong_share_semibold_and_body_stays_regular() {
    for size in [TYPE_TITLE, TYPE_BODY, TYPE_CAPTION] {
        let title = display(size);
        let label = strong(size);
        assert_eq!(title.family, egui::FontFamily::Name("m725-semibold".into()));
        assert_eq!(label.family, egui::FontFamily::Name("m725-semibold".into()));
        assert_eq!(title.size, size);
        assert_eq!(label.size, size);
        let copy = body(size);
        assert_eq!(copy.family, egui::FontFamily::Proportional);
        assert_eq!(copy.size, size);
    }
}

#[test]
fn color_mix_reaches_both_ends_and_blends_between() {
    let a = Color32::from_rgb(10, 20, 30);
    let b = Color32::from_rgb(110, 220, 230);
    assert_eq!(mix(a, b, 0.0), a);
    assert_eq!(mix(a, b, 1.0), b);
    let mid = mix(a, b, 0.5);
    assert!((60..=61).contains(&mid.r()));
    assert!((120..=121).contains(&mid.g()));
    assert!((130..=131).contains(&mid.b()));
    assert_eq!(mix(a, b, -1.0), a);
    assert_eq!(mix(a, b, 2.0), b);
}

#[test]
fn motion_timings_stay_soft_and_within_150_to_200_ms() {
    assert!((MOTION_FAST - 0.15).abs() < f32::EPSILON);
    assert!((MOTION_BASE - 0.18).abs() < f32::EPSILON);
    assert!((MOTION_SLOW - 0.20).abs() < f32::EPSILON);
    assert!(MOTION_FAST >= 0.15);
    assert!(MOTION_SLOW <= 0.20);
}

#[test]
fn theme_mode_defaults_to_dark_and_round_trips() {
    assert_eq!(ThemeMode::default(), ThemeMode::Dark);
    assert_eq!(ThemeMode::ALL, [ThemeMode::Light, ThemeMode::Dark, ThemeMode::System]);
    for mode in ThemeMode::ALL {
        assert_eq!(ThemeMode::parse(mode.as_str()), Some(mode));
        assert_eq!(ThemeMode::parse(&format!("  {}  ", mode.as_str().to_uppercase())), Some(mode));
        assert_eq!(
            mode.preference(),
            match mode {
                ThemeMode::Light => egui::ThemePreference::Light,
                ThemeMode::Dark => egui::ThemePreference::Dark,
                ThemeMode::System => egui::ThemePreference::System,
            }
        );
    }
    assert_eq!(ThemeMode::parse("midnight"), None);
    assert_eq!(ThemeMode::parse(""), None);
    assert_eq!(encode_settings(ThemeMode::Dark), "theme=dark\n");
    assert_eq!(parse_settings("theme=dark\n"), ThemeMode::Dark);
    assert_eq!(parse_settings("theme = dark\n"), ThemeMode::Dark);
    assert_eq!(parse_settings("other=1\ntheme=light\n"), ThemeMode::Light);
    assert_eq!(parse_settings("theme=sepia\n"), ThemeMode::Dark);
    assert_eq!(parse_settings(""), ThemeMode::Dark);
    assert_eq!(parse_settings("theme=system\n"), ThemeMode::System);
}

#[test]
fn theme_choice_is_remembered_in_the_settings_file() {
    let dir = std::env::temp_dir().join(format!(
        "m725-ui-settings-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("nested").join(SETTINGS_FILE);

    // No file yet: the app's default appearance is Dark.
    assert_eq!(load_mode_from(&path), ThemeMode::Dark);

    save_mode_to(&path, ThemeMode::Dark).expect("save dark");
    assert_eq!(load_mode_from(&path), ThemeMode::Dark);
    save_mode_to(&path, ThemeMode::Light).expect("save light");
    assert_eq!(load_mode_from(&path), ThemeMode::Light);
    save_mode_to(&path, ThemeMode::System).expect("save system");
    assert_eq!(load_mode_from(&path), ThemeMode::System);

    // Corrupt or unknown content falls back to Dark rather than failing.
    std::fs::write(&path, "theme=purple\n").unwrap();
    assert_eq!(load_mode_from(&path), ThemeMode::Dark);
    std::fs::write(&path, "not a settings file").unwrap();
    assert_eq!(load_mode_from(&path), ThemeMode::Dark);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn apply_mode_switches_live_and_system_follows_the_os_theme() {
    let ctx = egui::Context::default();

    // Dark applies without a restart: tokens, egui visuals, and shadows swap.
    assert_eq!(theme::apply_mode(&ctx, ThemeMode::Dark), egui::Theme::Dark);
    assert!(theme::is_dark());
    assert_eq!(TEXT(), DARK.text);
    assert_eq!(CARD(), DARK.card);
    assert_eq!(PANEL(), DARK.panel);
    assert_eq!(BG_TOP(), DARK.bg_top);
    assert_eq!(GRAIN_TINT().a(), DARK.grain_tint.a());
    assert_eq!(SHADOW_CARD().blur, DARK.shadow_card.blur);
    assert_eq!(
        ctx.style_of(egui::Theme::Dark).visuals.override_text_color,
        Some(DARK.text)
    );
    assert_eq!(ctx.style_of(egui::Theme::Dark).visuals.panel_fill, DARK.panel);

    // Light comes back live.
    assert_eq!(theme::apply_mode(&ctx, ThemeMode::Light), egui::Theme::Light);
    assert!(!theme::is_dark());
    assert_eq!(TEXT(), LIGHT.text);
    assert_eq!(CARD(), LIGHT.card);
    assert_eq!(
        ctx.style_of(egui::Theme::Light).visuals.override_text_color,
        Some(LIGHT.text)
    );

    // System follows the OS theme delivered in the raw input. Headless: signal
    // a dark OS and confirm the dark palette engages; then a light OS.
    let mut out = ctx.run_ui(
        egui::RawInput {
            system_theme: Some(egui::Theme::Dark),
            ..Default::default()
        },
        |_| {},
    );
    out.textures_delta.clear();
    assert_eq!(theme::apply_mode(&ctx, ThemeMode::System), egui::Theme::Dark);
    assert!(theme::is_dark());
    assert_eq!(TEXT(), DARK.text);

    let mut out = ctx.run_ui(
        egui::RawInput {
            system_theme: Some(egui::Theme::Light),
            ..Default::default()
        },
        |_| {},
    );
    out.textures_delta.clear();
    assert_eq!(theme::apply_mode(&ctx, ThemeMode::System), egui::Theme::Light);
    assert!(!theme::is_dark());
    assert_eq!(TEXT(), LIGHT.text);

    // With no OS signal at all, System follows egui's own fallback rather than
    // desyncing from it; the palette always matches the effective theme.
    let bare = egui::Context::default();
    let effective = theme::apply_mode(&bare, ThemeMode::System);
    assert_eq!(effective, bare.theme());
    assert_eq!(theme::is_dark(), effective == egui::Theme::Dark);
    let expected = if effective == egui::Theme::Dark {
        DARK.text
    } else {
        LIGHT.text
    };
    assert_eq!(TEXT(), expected);

    // Leave the process-wide palette on light for any later reader.
    let _ = theme::apply_mode(&ctx, ThemeMode::Light);
}
