use t2a_studio::headless_capture::render_state_snapshot_png;
use t2a_studio::state::StudioState;
use t2a_studio::syntax::{color_for_token_in_theme, SyntaxTokenKind};
use t2a_studio::theme::{StudioPalette, ThemeGrade, PALETTE_DARK, PALETTE_LIGHT};

fn relative_luminance(c: egui::Color32) -> f64 {
    let ch = |u: u8| -> f64 {
        let v = u as f64 / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
}

fn wcag_contrast(fg: egui::Color32, bg: egui::Color32) -> f64 {
    let l1 = relative_luminance(fg);
    let l2 = relative_luminance(bg);
    (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
}

fn assert_palette_wcag_and_no_violet(name: &str, p: &StudioPalette) {
    let pairs = [
        ("ink_primary on bg_canvas", p.ink_primary, p.bg_canvas),
        ("ink_primary on bg_card", p.ink_primary, p.bg_card),
        ("ink_secondary on bg_panel", p.ink_secondary, p.bg_panel),
        ("ink_muted on bg_canvas", p.ink_muted, p.bg_canvas),
        ("ink_muted on bg_card", p.ink_muted, p.bg_card),
        ("accent_ink on accent", p.accent_ink, p.accent),
        ("accent on bg_card", p.accent, p.bg_card),
        ("pass on pass_bg", p.pass, p.pass_bg),
        ("warn on warn_bg", p.warn, p.warn_bg),
        ("fail on fail_bg", p.fail, p.fail_bg),
        ("hud_ink_primary on optical", p.hud_ink_primary, p.bg_optical_bay),
        ("syntax_keyword on bg_code", p.syntax_keyword, p.bg_code),
        ("syntax_three_tsl on bg_code", p.syntax_three_tsl, p.bg_code),
        ("syntax_string on bg_code", p.syntax_string, p.bg_code),
        ("syntax_number on bg_code", p.syntax_number, p.bg_code),
        ("syntax_comment on bg_code", p.syntax_comment, p.bg_code),
    ];
    for (pair_name, fg, bg) in pairs {
        let cr = wcag_contrast(fg, bg);
        assert!(
            cr >= 4.5,
            "{name} pair '{pair_name}' contrast {cr:.2}:1 below WCAG AA 4.5:1"
        );
    }

    for kind in [
        SyntaxTokenKind::Keyword,
        SyntaxTokenKind::ThreeOrTsl,
        SyntaxTokenKind::StringLit,
        SyntaxTokenKind::NumberLit,
        SyntaxTokenKind::Comment,
        SyntaxTokenKind::Punctuation,
        SyntaxTokenKind::Identifier,
    ] {
        let c = color_for_token_in_theme(kind, p);
        let is_violet = c.b() > c.g().saturating_add(40) && c.r() > c.g().saturating_add(20);
        assert!(!is_violet, "{name} syntax token {kind:?} rendered banned violet {c:?}");
    }
    for (label, c) in [("accent", p.accent), ("signal", p.signal), ("bg_canvas", p.bg_canvas)] {
        let is_violet = c.b() > c.g().saturating_add(40) && c.r() > c.g().saturating_add(20);
        assert!(!is_violet, "{name} token {label} rendered banned violet {c:?}");
    }
}

#[test]
fn dealt_light_and_dark_palettes_pass_wcag_aa_and_zero_violet() {
    assert_palette_wcag_and_no_violet("PALETTE_LIGHT (cool-grey-cobalt)", &PALETTE_LIGHT);
    assert_palette_wcag_and_no_violet("PALETTE_DARK (green-black-bone)", &PALETTE_DARK);
}

#[test]
fn theme_grade_toggle_renders_distinct_light_and_dark_frames() {
    let mut state = StudioState::new(Some("01-kitbash-turret"));
    assert_eq!(state.theme_grade, ThemeGrade::Light);
    let light_bytes = render_state_snapshot_png(&mut state, 1440, 900, 1.0).expect("light png");
    let light_img = image::load_from_memory(&light_bytes).expect("valid light png").to_rgba8();
    assert_eq!(light_img.dimensions(), (1440, 900));

    state.theme_grade = state.theme_grade.toggle();
    assert_eq!(state.theme_grade, ThemeGrade::Dark);
    let dark_bytes = render_state_snapshot_png(&mut state, 1440, 900, 1.0).expect("dark png");
    let dark_img = image::load_from_memory(&dark_bytes).expect("valid dark png").to_rgba8();
    assert_eq!(dark_img.dimensions(), (1440, 900));
    assert_ne!(light_bytes, dark_bytes);

    let light_px = light_img.get_pixel(1420, 880);
    let dark_px = dark_img.get_pixel(1420, 880);
    let light_mean = (light_px[0] as u32 + light_px[1] as u32 + light_px[2] as u32) / 3;
    let dark_mean = (dark_px[0] as u32 + dark_px[1] as u32 + dark_px[2] as u32) / 3;
    assert!(light_mean > 180, "light chrome pixel should be bright, got {light_px:?}");
    assert!(dark_mean < 60, "dark chrome pixel should be dark, got {dark_px:?}");
}

#[test]
fn status_banner_truncates_before_dismiss_without_overlap() {
    let ctx = egui::Context::default();
    t2a_studio::theme::apply_studio_theme(&ctx, ThemeGrade::Dark);
    let backend = t2a_studio::backend::StudioBackend::new_offline();
    let mut state = StudioState::new(None);
    state.status_banner = Some(format!(
        "Flagship exported (40088 tris · VRM 1.0 VERIFIED · NeDO 0 Penetrations) -> {}",
        "G:\\VeryLongExportPathSegment\\".repeat(8)
    ));
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(1080.0, 680.0));
    let mut out = ctx.run_ui(egui::RawInput { screen_rect: Some(rect), ..Default::default() }, |ui| {
        t2a_studio::render_workbench_ui(ui, &mut state, &backend);
    });
    out.textures_delta.clear();
    let mut banner_rect = None;
    let mut dismiss_rect = None;
    for shape in out.shapes {
        if let egui::Shape::Text(t) = shape.shape {
            let txt = t.galley.text();
            let r = t.visual_bounding_rect();
            if txt.starts_with("Flagship exported") { banner_rect = Some(r); }
            if txt == "Dismiss" { dismiss_rect = Some(r); }
        }
    }
    let (b, d) = (banner_rect.expect("banner text"), dismiss_rect.expect("dismiss text"));
    assert!(b.right() + 4.0 <= d.left(), "banner {b:?} overlaps Dismiss {d:?}");
    assert!(b.bottom() < 160.0 && d.bottom() < 160.0, "banner expanded vertically: {b:?} / {d:?}");
}
