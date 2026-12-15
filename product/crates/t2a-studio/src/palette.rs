use egui::Color32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeGrade {
    #[default]
    Light,
    Dark,
}

impl ThemeGrade {
    pub const fn toggle(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StudioPalette {
    pub is_dark: bool,
    pub bg_canvas: Color32,
    pub bg_panel: Color32,
    pub bg_card: Color32,
    pub bg_recessed: Color32,
    pub bg_hover: Color32,
    pub bg_active: Color32,
    pub bg_code: Color32,
    pub bg_gutter: Color32,
    pub bg_code_active_line: Color32,
    pub bg_code_gutter_active: Color32,
    pub bg_optical_bay: Color32,
    pub bg_hud_overlay: Color32,
    pub border: Color32,
    pub border_subtle: Color32,
    pub border_strong: Color32,
    pub image_outline: Color32,
    pub optical_outline: Color32,
    pub ink_primary: Color32,
    pub ink_secondary: Color32,
    pub ink_muted: Color32,
    pub ink_dim: Color32,
    pub hud_ink_primary: Color32,
    pub hud_ink_secondary: Color32,
    pub hud_ink_muted: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_press: Color32,
    pub accent_ink: Color32,
    pub accent_tint: Color32,
    pub signal: Color32,
    pub signal_tint: Color32,
    pub ink_fill: Color32,
    pub ink_fill_text: Color32,
    pub pass: Color32,
    pub pass_bg: Color32,
    pub pass_border: Color32,
    pub warn: Color32,
    pub warn_bg: Color32,
    pub warn_border: Color32,
    pub fail: Color32,
    pub fail_bg: Color32,
    pub fail_border: Color32,
    pub syntax_keyword: Color32,
    pub syntax_three_tsl: Color32,
    pub syntax_string: Color32,
    pub syntax_number: Color32,
    pub syntax_comment: Color32,
    pub syntax_punctuation: Color32,
    pub syntax_identifier: Color32,
}

// WHY(invariant): Pure neutral white 10% `IMAGE_OUTLINE` avoids tinted edge halos on dark image frames.
pub const IMAGE_OUTLINE: Color32 = Color32::from_rgba_premultiplied(26, 26, 26, 26);

pub const OPTICAL_BAY_CLEAR_SRGB: [f64; 4] = [17.0 / 255.0, 19.0 / 255.0, 24.0 / 255.0, 1.0];
pub const CLEAR_CANVAS_SRGB: [f64; 4] = OPTICAL_BAY_CLEAR_SRGB;

pub const PALETTE_LIGHT: StudioPalette = StudioPalette {
    is_dark: false,
    bg_canvas: Color32::from_rgb(238, 240, 243),
    bg_panel: Color32::from_rgb(247, 248, 250),
    bg_card: Color32::from_rgb(255, 255, 255),
    bg_recessed: Color32::from_rgb(226, 229, 234),
    bg_hover: Color32::from_rgb(231, 235, 240),
    bg_active: Color32::from_rgb(220, 225, 232),
    bg_code: Color32::from_rgb(255, 255, 255),
    bg_gutter: Color32::from_rgb(244, 246, 249),
    bg_code_active_line: Color32::from_rgb(238, 241, 252),
    bg_code_gutter_active: Color32::from_rgb(230, 235, 249),
    bg_optical_bay: Color32::from_rgb(17, 19, 24),
    bg_hud_overlay: Color32::from_rgba_premultiplied(12, 13, 18, 214),
    border: Color32::from_rgb(210, 215, 224),
    border_subtle: Color32::from_rgb(225, 229, 236),
    border_strong: Color32::from_rgb(159, 168, 183),
    image_outline: Color32::from_rgba_premultiplied(0, 0, 0, 26),
    optical_outline: Color32::from_rgba_premultiplied(28, 28, 28, 28),
    ink_primary: Color32::from_rgb(11, 12, 14),
    ink_secondary: Color32::from_rgb(56, 61, 71),
    ink_muted: Color32::from_rgb(82, 89, 102),
    ink_dim: Color32::from_rgb(110, 118, 133),
    hud_ink_primary: Color32::from_rgb(241, 243, 246),
    hud_ink_secondary: Color32::from_rgb(184, 192, 204),
    hud_ink_muted: Color32::from_rgb(142, 151, 166),
    accent: Color32::from_rgb(31, 45, 230),
    accent_hover: Color32::from_rgb(23, 34, 190),
    accent_press: Color32::from_rgb(17, 26, 153),
    accent_ink: Color32::from_rgb(255, 255, 255),
    accent_tint: Color32::from_rgb(233, 236, 252),
    signal: Color32::from_rgb(11, 102, 120),
    signal_tint: Color32::from_rgb(229, 243, 246),
    ink_fill: Color32::from_rgb(11, 12, 14),
    ink_fill_text: Color32::from_rgb(255, 255, 255),
    pass: Color32::from_rgb(12, 107, 66),
    pass_bg: Color32::from_rgb(231, 246, 238),
    pass_border: Color32::from_rgb(158, 216, 188),
    warn: Color32::from_rgb(143, 82, 4),
    warn_bg: Color32::from_rgb(253, 244, 227),
    warn_border: Color32::from_rgb(231, 200, 139),
    fail: Color32::from_rgb(184, 32, 42),
    fail_bg: Color32::from_rgb(253, 236, 236),
    fail_border: Color32::from_rgb(235, 168, 173),
    syntax_keyword: Color32::from_rgb(24, 54, 178),
    syntax_three_tsl: Color32::from_rgb(11, 102, 120),
    syntax_string: Color32::from_rgb(14, 110, 68),
    syntax_number: Color32::from_rgb(148, 73, 6),
    syntax_comment: Color32::from_rgb(88, 96, 109),
    syntax_punctuation: Color32::from_rgb(82, 89, 102),
    syntax_identifier: Color32::from_rgb(11, 12, 14),
};

pub const PALETTE_DARK: StudioPalette = StudioPalette {
    is_dark: true,
    bg_canvas: Color32::from_rgb(22, 28, 26),
    bg_panel: Color32::from_rgb(27, 34, 32),
    bg_card: Color32::from_rgb(31, 39, 37),
    bg_recessed: Color32::from_rgb(19, 24, 22),
    bg_hover: Color32::from_rgb(39, 49, 46),
    bg_active: Color32::from_rgb(48, 61, 57),
    bg_code: Color32::from_rgb(17, 22, 20),
    bg_gutter: Color32::from_rgb(21, 27, 25),
    bg_code_active_line: Color32::from_rgb(29, 39, 36),
    bg_code_gutter_active: Color32::from_rgb(33, 44, 41),
    bg_optical_bay: Color32::from_rgb(14, 18, 17),
    bg_hud_overlay: Color32::from_rgba_premultiplied(12, 15, 15, 218),
    border: Color32::from_rgb(44, 55, 52),
    border_subtle: Color32::from_rgb(35, 44, 41),
    border_strong: Color32::from_rgb(67, 83, 78),
    image_outline: IMAGE_OUTLINE,
    optical_outline: Color32::from_rgba_premultiplied(28, 28, 28, 28),
    ink_primary: Color32::from_rgb(227, 226, 218),
    ink_secondary: Color32::from_rgb(189, 190, 182),
    ink_muted: Color32::from_rgb(148, 156, 150),
    ink_dim: Color32::from_rgb(111, 120, 115),
    hud_ink_primary: Color32::from_rgb(241, 243, 246),
    hud_ink_secondary: Color32::from_rgb(184, 192, 204),
    hud_ink_muted: Color32::from_rgb(142, 151, 166),
    accent: Color32::from_rgb(159, 199, 184),
    accent_hover: Color32::from_rgb(181, 214, 201),
    accent_press: Color32::from_rgb(136, 179, 163),
    accent_ink: Color32::from_rgb(22, 28, 26),
    accent_tint: Color32::from_rgb(33, 51, 45),
    signal: Color32::from_rgb(142, 200, 182),
    signal_tint: Color32::from_rgb(30, 48, 43),
    ink_fill: Color32::from_rgb(227, 226, 218),
    ink_fill_text: Color32::from_rgb(22, 28, 26),
    pass: Color32::from_rgb(87, 209, 150),
    pass_bg: Color32::from_rgb(21, 46, 35),
    pass_border: Color32::from_rgb(40, 92, 69),
    warn: Color32::from_rgb(230, 176, 92),
    warn_bg: Color32::from_rgb(46, 37, 22),
    warn_border: Color32::from_rgb(94, 74, 37),
    fail: Color32::from_rgb(242, 114, 114),
    fail_bg: Color32::from_rgb(51, 27, 28),
    fail_border: Color32::from_rgb(107, 49, 52),
    syntax_keyword: Color32::from_rgb(226, 158, 110),
    syntax_three_tsl: Color32::from_rgb(142, 200, 182),
    syntax_string: Color32::from_rgb(155, 214, 150),
    syntax_number: Color32::from_rgb(232, 196, 120),
    syntax_comment: Color32::from_rgb(138, 148, 142),
    syntax_punctuation: Color32::from_rgb(158, 168, 162),
    syntax_identifier: Color32::from_rgb(227, 226, 218),
};

pub const fn palette_for(grade: ThemeGrade) -> &'static StudioPalette {
    match grade {
        ThemeGrade::Light => &PALETTE_LIGHT,
        ThemeGrade::Dark => &PALETTE_DARK,
    }
}

pub const fn clear_surface_srgb(grade: ThemeGrade) -> [f64; 4] {
    match grade {
        ThemeGrade::Light => [238.0 / 255.0, 240.0 / 255.0, 243.0 / 255.0, 1.0],
        ThemeGrade::Dark => [22.0 / 255.0, 28.0 / 255.0, 26.0 / 255.0, 1.0],
    }
}
