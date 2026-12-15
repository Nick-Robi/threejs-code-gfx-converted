use egui::style::WidgetVisuals;
use egui::{
    Align2, Color32, Context, CornerRadius, Frame, Margin, Pos2, Rect, Sense, Shadow, Stroke,
    StrokeKind, TextStyle, Ui, Vec2, Visuals,
};

use crate::fonts::{
    font_body, font_medium, font_mono, font_mono_medium, font_title, install_studio_fonts,
    text_medium,
};
use crate::icons::{draw_icon, IconKind};

pub use crate::palette::*;

fn set_widget_visuals(w: &mut WidgetVisuals, fill: Color32, stroke: Color32, fg: Color32, fg_w: f32) {
    w.bg_fill = fill;
    w.weak_bg_fill = fill;
    w.bg_stroke = Stroke::new(1.0, stroke);
    w.fg_stroke = Stroke::new(fg_w, fg);
    w.corner_radius = CornerRadius::same(4);
}

pub fn apply_studio_theme(ctx: &Context, grade: ThemeGrade) {
    install_studio_fonts(ctx);
    let p = palette_for(grade);

    let mut visuals = if p.is_dark { Visuals::dark() } else { Visuals::light() };
    visuals.dark_mode = p.is_dark;
    visuals.panel_fill = p.bg_panel;
    visuals.window_fill = p.bg_card;
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(6);
    visuals.extreme_bg_color = p.bg_code;
    visuals.text_edit_bg_color = Some(p.bg_code);
    visuals.faint_bg_color = p.bg_recessed;
    visuals.override_text_color = Some(p.ink_primary);
    visuals.weak_text_color = Some(p.ink_muted);
    visuals.hyperlink_color = p.accent;
    visuals.warn_fg_color = p.warn;
    visuals.error_fg_color = p.fail;
    visuals.slider_trailing_fill = true;
    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(
        p.accent.r(),
        p.accent.g(),
        p.accent.b(),
        if p.is_dark { 64 } else { 34 },
    );
    visuals.selection.stroke = Stroke::new(1.0, p.accent);
    visuals.popup_shadow = Shadow {
        offset: [0, 4],
        blur: 14,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(11, 12, 14, if p.is_dark { 96 } else { 24 }),
    };
    visuals.window_shadow = Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(11, 12, 14, if p.is_dark { 128 } else { 32 }),
    };

    set_widget_visuals(&mut visuals.widgets.noninteractive, p.bg_panel, p.border_subtle, p.ink_primary, 1.0);
    set_widget_visuals(&mut visuals.widgets.inactive, p.bg_card, p.border, p.ink_primary, 1.2);
    set_widget_visuals(&mut visuals.widgets.hovered, p.bg_hover, p.border_strong, p.ink_primary, 1.3);
    set_widget_visuals(&mut visuals.widgets.active, p.bg_active, p.accent, p.ink_primary, 1.4);
    set_widget_visuals(&mut visuals.widgets.open, p.bg_hover, p.accent, p.ink_primary, 1.2);

    ctx.set_theme(if p.is_dark { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.all_styles_mut(|style| {
        style.visuals = visuals.clone();
        style.spacing.item_spacing = Vec2::new(7.0, 6.0);
        style.spacing.button_padding = Vec2::new(10.0, 5.0);
        style.spacing.window_margin = Margin::same(14);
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

pub fn apply_dcc_theme(ctx: &Context) {
    apply_studio_theme(ctx, ThemeGrade::Light);
}

pub fn header_frame(p: &StudioPalette) -> Frame {
    Frame::NONE.fill(p.bg_card).inner_margin(Margin::symmetric(14, 0)).stroke(Stroke::new(1.0, p.border))
}

pub fn menu_bar_frame(p: &StudioPalette) -> Frame {
    Frame::NONE.fill(p.bg_panel).inner_margin(Margin::symmetric(8, 0)).stroke(Stroke::new(1.0, p.border))
}

pub fn toolbar_frame(p: &StudioPalette) -> Frame {
    Frame::NONE.fill(p.bg_card).inner_margin(Margin::symmetric(10, 0)).stroke(Stroke::new(1.0, p.border))
}

pub fn status_bar_frame(p: &StudioPalette) -> Frame {
    Frame::NONE.fill(p.bg_panel).inner_margin(Margin::symmetric(10, 0)).stroke(Stroke::new(1.0, p.border))
}

pub fn activity_bar_frame(p: &StudioPalette) -> Frame {
    Frame::NONE.fill(p.bg_panel).inner_margin(Margin::symmetric(0, 6)).stroke(Stroke::new(1.0, p.border))
}

pub fn side_panel_frame(p: &StudioPalette) -> Frame {
    Frame::NONE.fill(p.bg_panel).inner_margin(Margin::symmetric(14, 12)).stroke(Stroke::new(1.0, p.border))
}

pub fn canvas_frame(p: &StudioPalette) -> Frame {
    Frame::NONE.fill(p.bg_canvas).inner_margin(Margin::symmetric(14, 10))
}

pub fn card_frame(p: &StudioPalette) -> Frame {
    Frame::NONE
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(10))
}

pub fn popover_frame(p: &StudioPalette) -> Frame {
    Frame::NONE
        .fill(p.bg_card)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(8))
        .shadow(Shadow {
            offset: [0, 6],
            blur: 18,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(11, 12, 14, if p.is_dark { 120 } else { 28 }),
        })
        .inner_margin(Margin::same(14))
}

// WHY(invariant): Concentric `CornerRadius` (outer 6px = inner 4px + 2px padding) keeps segmented controls crisp.
pub fn segmented_track_frame(p: &StudioPalette) -> Frame {
    Frame::NONE
        .fill(p.bg_recessed)
        .stroke(Stroke::new(1.0, p.border_subtle))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(2))
}

pub fn section_heading(ui: &mut Ui, p: &StudioPalette, title: &str) {
    ui.label(text_medium(title, 13.5, p.ink_primary));
}

pub fn hairline_divider(ui: &mut Ui, p: &StudioPalette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(1.0), 1.0), Sense::hover());
    ui.painter().line_segment(
        [Pos2::new(rect.left(), rect.center().y), Pos2::new(rect.right(), rect.center().y)],
        Stroke::new(1.0, p.border_subtle),
    );
}

pub fn vertical_hairline(ui: &mut Ui, p: &StudioPalette, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, height), Sense::hover());
    ui.painter().line_segment(
        [Pos2::new(rect.center().x, rect.top()), Pos2::new(rect.center().x, rect.bottom())],
        Stroke::new(1.0, p.border),
    );
}

pub fn badge_chip(ui: &mut Ui, label: &str, bg: Color32, fg: Color32, border: Color32) {
    let galley = ui.painter().layout_no_wrap(label.to_string(), font_mono(11.5), fg);
    let size = Vec2::new(galley.rect.width() + 14.0, 20.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), bg);
    painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, border), StrokeKind::Inside);
    painter.galley(Pos2::new(rect.left() + 7.0, rect.center().y - galley.rect.height() * 0.5), galley, fg);
}

pub fn segmented_button(
    ui: &mut Ui,
    p: &StudioPalette,
    label: &str,
    selected: bool,
    min_w: f32,
) -> egui::Response {
    let fg = if selected { p.ink_primary } else { p.ink_muted };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font_medium(12.0), fg);
    let w = (galley.rect.width() + 18.0).max(min_w);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
    let fill = if selected { p.bg_card } else if resp.hovered() { p.bg_hover } else { Color32::TRANSPARENT };
    let text_col = if selected || resp.hovered() { p.ink_primary } else { p.ink_muted };
    let painter = ui.painter();
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, CornerRadius::same(4), fill);
    }
    if selected {
        painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, p.border), StrokeKind::Inside);
    }
    painter.galley(
        Pos2::new(rect.center().x - galley.rect.width() * 0.5, rect.center().y - galley.rect.height() * 0.5),
        galley,
        text_col,
    );
    resp
}

pub fn ink_toggle_chip(
    ui: &mut Ui,
    p: &StudioPalette,
    label: &str,
    enabled: bool,
) -> egui::Response {
    let fg = if enabled { p.ink_fill_text } else { p.ink_secondary };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font_medium(12.0), fg);
    let size = Vec2::new(galley.rect.width() + 18.0, 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if enabled { p.ink_fill } else if resp.hovered() { p.bg_hover } else { p.bg_card };
    let border = if enabled { p.ink_fill } else if resp.hovered() { p.border_strong } else { p.border };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, border), StrokeKind::Inside);
    painter.galley(Pos2::new(rect.left() + 9.0, rect.center().y - galley.rect.height() * 0.5), galley, fg);
    resp
}

pub fn secondary_icon_button(
    ui: &mut Ui,
    p: &StudioPalette,
    icon: IconKind,
    label: &str,
    active: bool,
) -> egui::Response {
    let fg_measure = if active { p.ink_fill_text } else { p.ink_primary };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font_medium(12.5), fg_measure);
    let size = Vec2::new(10.0 + 13.0 + 6.0 + galley.rect.width() + 10.0, 28.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if active { p.ink_fill } else if resp.hovered() { p.bg_hover } else { p.bg_card };
    let border_col = if active { p.ink_fill } else if resp.hovered() { p.border_strong } else { p.border };
    let fg = if active { p.ink_fill_text } else if resp.hovered() { p.ink_primary } else { p.ink_secondary };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, border_col), StrokeKind::Inside);
    let icon_rect = Rect::from_center_size(Pos2::new(rect.left() + 16.5, rect.center().y), Vec2::splat(13.0));
    draw_icon(painter, icon_rect, icon, fg);
    painter.galley(Pos2::new(rect.left() + 29.0, rect.center().y - galley.rect.height() * 0.5), galley, fg);
    resp
}

pub fn compact_icon_button(
    ui: &mut Ui,
    p: &StudioPalette,
    icon: IconKind,
    tooltip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    let fill = if resp.hovered() { p.bg_hover } else { p.bg_card };
    let border = if resp.hovered() { p.border_strong } else { p.border };
    let fg = if resp.hovered() { p.ink_primary } else { p.ink_secondary };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, border), StrokeKind::Inside);
    draw_icon(painter, Rect::from_center_size(rect.center(), Vec2::splat(14.0)), icon, fg);
    resp.on_hover_text(tooltip)
}

pub fn toolbar_toggle_icon_button(
    ui: &mut Ui,
    p: &StudioPalette,
    icon: IconKind,
    active: bool,
    tooltip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    let fill = if active {
        p.accent_tint
    } else if resp.hovered() {
        p.bg_hover
    } else {
        Color32::TRANSPARENT
    };
    let border = if active {
        p.accent
    } else if resp.hovered() {
        p.border_strong
    } else {
        p.border_subtle
    };
    let fg = if active {
        p.accent
    } else if resp.hovered() {
        p.ink_primary
    } else {
        p.ink_secondary
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    painter.rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0, border), StrokeKind::Inside);
    draw_icon(painter, Rect::from_center_size(rect.center(), Vec2::splat(14.0)), icon, fg);
    resp.on_hover_text(tooltip)
}

pub fn menu_separator(ui: &mut Ui, p: &StudioPalette) {
    ui.add_space(3.0);
    hairline_divider(ui, p);
    ui.add_space(3.0);
}

pub fn menu_action_item(
    ui: &mut Ui,
    p: &StudioPalette,
    icon: Option<IconKind>,
    label: &str,
    shortcut: &str,
    enabled: bool,
) -> bool {
    let w = ui.available_width().max(216.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 26.0), sense);
    if enabled && resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(4), p.bg_hover);
    }
    let fg = if !enabled { p.ink_dim } else { p.ink_primary };
    let ic = if !enabled { p.ink_dim } else if resp.hovered() { p.accent } else { p.ink_secondary };
    if let Some(kind) = icon {
        let icon_rect = Rect::from_center_size(Pos2::new(rect.left() + 14.0, rect.center().y), Vec2::splat(13.0));
        draw_icon(ui.painter(), icon_rect, kind, ic);
    }
    let lbl_x = rect.left() + 28.0;
    let galley = ui.painter().layout_no_wrap(label.to_string(), font_medium(12.5), fg);
    ui.painter().galley(Pos2::new(lbl_x, rect.center().y - galley.rect.height() * 0.5), galley, fg);
    if !shortcut.is_empty() {
        ui.painter().text(
            Pos2::new(rect.right() - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            shortcut,
            font_mono_medium(11.0),
            p.ink_muted,
        );
    }
    let triggered = enabled && resp.clicked();
    if triggered {
        ui.close();
    }
    triggered
}

pub fn menu_toggle_item(
    ui: &mut Ui,
    p: &StudioPalette,
    checked: bool,
    label: &str,
    shortcut: &str,
) -> bool {
    let icon = checked.then_some(IconKind::Check);
    menu_action_item(ui, p, icon, label, shortcut, true)
}

pub fn primary_cta_button(ui: &mut Ui, p: &StudioPalette, label: &str) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), font_title(12.5), p.accent_ink);
    let size = Vec2::new((galley.rect.width() + 42.0).max(142.0), 30.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let is_down = resp.is_pointer_button_down_on();
    let fill = if is_down { p.accent_press } else if resp.hovered() { p.accent_hover } else { p.accent };
    let draw_rect = rect.translate(Vec2::new(0.0, if is_down { 0.5 } else { 0.0 }));
    let painter = ui.painter();
    painter.rect_filled(draw_rect, CornerRadius::same(4), fill);
    let icon_rect = Rect::from_center_size(Pos2::new(draw_rect.left() + 17.0, draw_rect.center().y), Vec2::splat(11.0));
    draw_icon(painter, icon_rect, IconKind::Play, p.accent_ink);
    painter.galley(Pos2::new(draw_rect.left() + 29.0, draw_rect.center().y - galley.rect.height() * 0.5), galley, p.accent_ink);
    resp
}

pub fn danger_cta_button(ui: &mut Ui, p: &StudioPalette, label: &str) -> egui::Response {
    let white = Color32::WHITE;
    let galley = ui.painter().layout_no_wrap(label.to_string(), font_title(12.5), white);
    let size = Vec2::new((galley.rect.width() + 40.0).max(116.0), 30.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let fill = if resp.hovered() { p.fail.linear_multiply(0.92) } else { p.fail };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), fill);
    let icon_rect = Rect::from_center_size(Pos2::new(rect.left() + 16.0, rect.center().y), Vec2::splat(11.0));
    draw_icon(painter, icon_rect, IconKind::Stop, white);
    painter.galley(Pos2::new(rect.left() + 27.0, rect.center().y - galley.rect.height() * 0.5), galley, white);
    resp
}
