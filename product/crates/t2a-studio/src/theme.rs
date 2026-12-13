use egui::{
    Color32, Context, CornerRadius, Frame, Margin, Pos2, Rect, Sense, Stroke, StrokeKind,
    TextStyle, Ui, Vec2, Visuals,
};

use crate::fonts::{
    font_body, font_medium, font_mono, font_title, install_studio_fonts, text_medium, text_title,
};
use crate::icons::{draw_icon, IconKind};

pub const BG_CANVAS: Color32 = Color32::from_rgb(13, 14, 16);
pub const BG_PANEL: Color32 = Color32::from_rgb(20, 21, 24);
pub const BG_SURFACE: Color32 = Color32::from_rgb(24, 26, 30);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(28, 30, 34);
pub const BG_HOVER: Color32 = Color32::from_rgb(35, 38, 44);
pub const BG_ACTIVE: Color32 = Color32::from_rgb(42, 46, 54);
pub const BG_CODE: Color32 = Color32::from_rgb(14, 16, 19);
pub const BG_GUTTER: Color32 = Color32::from_rgb(17, 19, 23);

pub const BORDER: Color32 = Color32::from_rgb(42, 45, 52);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(32, 35, 41);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(60, 65, 75);
// WHY(invariant): Pure neutral white 10% `IMAGE_OUTLINE` avoids tinted edge halos on dark image frames.
pub const IMAGE_OUTLINE: Color32 = Color32::from_rgba_premultiplied(26, 26, 26, 26);

pub const BRONZE: Color32 = Color32::from_rgb(229, 160, 64);
pub const BRONZE_HOVER: Color32 = Color32::from_rgb(242, 188, 107);
pub const BRONZE_INK: Color32 = Color32::from_rgb(10, 11, 13);
pub const BRONZE_TINT: Color32 = Color32::from_rgb(36, 29, 20);

pub const ICE: Color32 = Color32::from_rgb(125, 180, 216);
pub const ICE_BRIGHT: Color32 = Color32::from_rgb(169, 208, 232);
pub const ICE_TINT: Color32 = Color32::from_rgb(22, 32, 40);

pub const EMERALD: Color32 = Color32::from_rgb(52, 199, 130);
pub const EMERALD_BG: Color32 = Color32::from_rgb(17, 37, 28);
pub const AMBER_WARN: Color32 = Color32::from_rgb(232, 170, 66);
pub const AMBER_WARN_BG: Color32 = Color32::from_rgb(39, 31, 18);
pub const CRIMSON: Color32 = Color32::from_rgb(240, 100, 100);
pub const CRIMSON_BG: Color32 = Color32::from_rgb(43, 21, 23);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(241, 243, 246);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(184, 190, 200);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(138, 145, 158);
pub const TEXT_DIM: Color32 = Color32::from_rgb(104, 111, 124);

pub const CLEAR_CANVAS_SRGB: [f64; 4] = [13.0 / 255.0, 14.0 / 255.0, 16.0 / 255.0, 1.0];

pub fn apply_dcc_theme(ctx: &Context) {
    install_studio_fonts(ctx);

    let mut visuals = Visuals::dark();
    visuals.dark_mode = true;
    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_ELEVATED;
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(6);
    visuals.extreme_bg_color = BG_CODE;
    visuals.text_edit_bg_color = Some(BG_CODE);
    visuals.faint_bg_color = BG_SURFACE;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.weak_text_color = Some(TEXT_MUTED);
    visuals.hyperlink_color = ICE;
    visuals.warn_fg_color = AMBER_WARN;
    visuals.error_fg_color = CRIMSON;
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(125, 180, 216, 56);
    visuals.selection.stroke = Stroke::new(1.0, ICE);

    visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(5);

    visuals.widgets.inactive.bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.weak_bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(5);

    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, BORDER_STRONG);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.2, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(5);

    visuals.widgets.active.bg_fill = BG_ACTIVE;
    visuals.widgets.active.weak_bg_fill = BG_ACTIVE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, BRONZE);
    visuals.widgets.active.fg_stroke = Stroke::new(1.4, TEXT_PRIMARY);
    visuals.widgets.active.corner_radius = CornerRadius::same(5);

    visuals.widgets.open.bg_fill = BG_HOVER;
    visuals.widgets.open.weak_bg_fill = BG_HOVER;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, BRONZE);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);

    ctx.all_styles_mut(|style| {
        style.visuals = visuals.clone();
        style.spacing.item_spacing = Vec2::new(6.0, 6.0);
        style.spacing.button_padding = Vec2::new(9.0, 5.0);
        style.spacing.window_margin = Margin::same(12);
        style.spacing.indent = 14.0;
        style.spacing.slider_width = 96.0;
        style.spacing.combo_width = 148.0;
        style.text_styles.insert(TextStyle::Heading, font_title(15.0));
        style.text_styles.insert(TextStyle::Body, font_body(13.0));
        style.text_styles.insert(TextStyle::Button, font_medium(12.5));
        style.text_styles.insert(TextStyle::Small, font_body(11.5));
        style.text_styles.insert(TextStyle::Monospace, font_mono(12.5));
    });
}

pub fn header_frame() -> Frame {
    Frame::NONE
        .fill(BG_PANEL)
        .inner_margin(Margin::symmetric(12, 0))
        .stroke(Stroke::new(1.0, BORDER))
}

pub fn panel_frame() -> Frame {
    Frame::NONE
        .fill(BG_PANEL)
        .inner_margin(Margin::symmetric(12, 10))
        .stroke(Stroke::new(1.0, BORDER))
}

pub fn canvas_frame() -> Frame {
    Frame::NONE
        .fill(BG_CANVAS)
        .inner_margin(Margin::symmetric(10, 8))
}

pub fn section_heading(ui: &mut Ui, title: &str) {
    ui.label(text_medium(title, 13.0, TEXT_PRIMARY));
}

pub fn hairline_divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(1.0), 1.0), Sense::hover());
    ui.painter().line_segment(
        [Pos2::new(rect.left(), rect.center().y), Pos2::new(rect.right(), rect.center().y)],
        Stroke::new(1.0, BORDER),
    );
}

pub fn vertical_hairline(ui: &mut Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, height), Sense::hover());
    ui.painter().line_segment(
        [Pos2::new(rect.center().x, rect.top()), Pos2::new(rect.center().x, rect.bottom())],
        Stroke::new(1.0, BORDER),
    );
}

pub fn badge_chip(ui: &mut Ui, label: &str, bg: Color32, fg: Color32, border: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_mono(11.5), fg);
    let size = Vec2::new(galley.rect.width() + 14.0, 21.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), bg);
    painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, border), StrokeKind::Inside);
    painter.galley(
        Pos2::new(rect.left() + 7.0, rect.center().y - galley.rect.height() * 0.5),
        galley,
        fg,
    );
}

pub fn tab_button(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
    let fill = if selected { BG_ELEVATED } else { Color32::TRANSPARENT };
    let stroke = if selected {
        Stroke::new(1.0, BRONZE)
    } else {
        Stroke::new(1.0, BORDER)
    };
    let fg = if selected { TEXT_PRIMARY } else { TEXT_MUTED };
    ui.add(
        egui::Button::new(text_medium(label, 12.0, fg))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(5))
            .min_size(Vec2::new(0.0, 26.0)),
    )
}

pub fn icon_action_button(
    ui: &mut Ui,
    icon: IconKind,
    label: &str,
    active: bool,
    accent: Color32,
) -> egui::Response {
    let font = font_medium(12.5);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, TEXT_PRIMARY);
    let size = Vec2::new(10.0 + 13.0 + 6.0 + galley.rect.width() + 10.0, 28.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if active || resp.hovered() {
        BG_HOVER
    } else {
        BG_ELEVATED
    };
    let border_col = if active {
        accent
    } else if resp.hovered() {
        BORDER_STRONG
    } else {
        BORDER
    };
    let fg = if active || resp.hovered() { TEXT_PRIMARY } else { TEXT_SECONDARY };
    let icon_col = if active { accent } else { fg };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(5), fill);
    painter.rect_stroke(rect, CornerRadius::same(5), Stroke::new(1.0, border_col), StrokeKind::Inside);
    let icon_rect = Rect::from_center_size(Pos2::new(rect.left() + 16.5, rect.center().y), Vec2::splat(13.0));
    draw_icon(painter, icon_rect, icon, icon_col);
    painter.galley(
        Pos2::new(rect.left() + 29.0, rect.center().y - galley.rect.height() * 0.5),
        galley,
        fg,
    );
    resp
}

pub fn bronze_cta_button(ui: &mut Ui, label: &str) -> egui::Response {
    let font = font_title(12.5);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, BRONZE_INK);
    let size = Vec2::new((galley.rect.width() + 40.0).max(140.0), 28.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if resp.hovered() { BRONZE_HOVER } else { BRONZE };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(5), fill);
    painter.rect_stroke(rect, CornerRadius::same(5), Stroke::new(1.0, BRONZE_HOVER), StrokeKind::Inside);
    let icon_rect = Rect::from_center_size(Pos2::new(rect.left() + 16.0, rect.center().y), Vec2::splat(11.0));
    draw_icon(painter, icon_rect, IconKind::Play, BRONZE_INK);
    painter.galley(
        Pos2::new(rect.left() + 28.0, rect.center().y - galley.rect.height() * 0.5),
        galley,
        BRONZE_INK,
    );
    resp
}

pub fn danger_cta_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(text_title(label, 12.5, TEXT_PRIMARY))
            .fill(Color32::from_rgb(180, 44, 52))
            .stroke(Stroke::new(1.0, CRIMSON))
            .corner_radius(CornerRadius::same(5))
            .min_size(Vec2::new(108.0, 28.0)),
    )
}
