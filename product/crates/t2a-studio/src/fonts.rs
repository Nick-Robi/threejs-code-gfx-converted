use std::sync::Arc;

use egui::{Color32, Context, FontData, FontDefinitions, FontFamily, FontId, RichText};

const GEIST_REGULAR: &[u8] = include_bytes!("../assets/fonts/Geist-Regular.ttf");
const GEIST_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Geist-Medium.ttf");
const GEIST_SEMIBOLD: &[u8] = include_bytes!("../assets/fonts/Geist-SemiBold.ttf");
const GEIST_MONO_REGULAR: &[u8] = include_bytes!("../assets/fonts/GeistMono-Regular.ttf");
const GEIST_MONO_MEDIUM: &[u8] = include_bytes!("../assets/fonts/GeistMono-Medium.ttf");

pub const FAMILY_MEDIUM: &str = "geist_medium";
pub const FAMILY_SEMIBOLD: &str = "geist_semibold";
pub const FAMILY_MONO_MEDIUM: &str = "geist_mono_medium";

pub fn medium_family() -> FontFamily {
    FontFamily::Name(Arc::from(FAMILY_MEDIUM))
}

pub fn semibold_family() -> FontFamily {
    FontFamily::Name(Arc::from(FAMILY_SEMIBOLD))
}

pub fn mono_medium_family() -> FontFamily {
    FontFamily::Name(Arc::from(FAMILY_MONO_MEDIUM))
}

pub fn build_studio_font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();

    fonts.font_data.insert(
        "geist_regular".to_owned(),
        Arc::new(FontData::from_static(GEIST_REGULAR)),
    );
    fonts.font_data.insert(
        "geist_medium".to_owned(),
        Arc::new(FontData::from_static(GEIST_MEDIUM)),
    );
    fonts.font_data.insert(
        "geist_semibold".to_owned(),
        Arc::new(FontData::from_static(GEIST_SEMIBOLD)),
    );
    fonts.font_data.insert(
        "geist_mono_regular".to_owned(),
        Arc::new(FontData::from_static(GEIST_MONO_REGULAR)),
    );
    fonts.font_data.insert(
        "geist_mono_medium".to_owned(),
        Arc::new(FontData::from_static(GEIST_MONO_MEDIUM)),
    );

    let prop_fallbacks = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mono_fallbacks = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    let mut prop = vec!["geist_regular".to_owned()];
    prop.extend(prop_fallbacks.iter().cloned());
    fonts.families.insert(FontFamily::Proportional, prop);

    let mut mono = vec!["geist_mono_regular".to_owned()];
    mono.extend(mono_fallbacks.iter().cloned());
    fonts.families.insert(FontFamily::Monospace, mono);

    let mut med = vec!["geist_medium".to_owned(), "geist_regular".to_owned()];
    med.extend(prop_fallbacks.iter().cloned());
    fonts.families.insert(medium_family(), med);

    let mut semi = vec![
        "geist_semibold".to_owned(),
        "geist_medium".to_owned(),
        "geist_regular".to_owned(),
    ];
    semi.extend(prop_fallbacks);
    fonts.families.insert(semibold_family(), semi);

    let mut mono_med = vec!["geist_mono_medium".to_owned(), "geist_mono_regular".to_owned()];
    mono_med.extend(mono_fallbacks);
    fonts.families.insert(mono_medium_family(), mono_med);

    fonts
}

pub fn install_studio_fonts(ctx: &Context) {
    ctx.set_fonts(build_studio_font_definitions());
}

pub fn font_title(size: f32) -> FontId {
    FontId::new(size, semibold_family())
}

pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, medium_family())
}

pub fn font_body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn font_mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn font_mono_medium(size: f32) -> FontId {
    FontId::new(size, mono_medium_family())
}

pub fn text_title(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(font_title(size)).color(color)
}

pub fn text_medium(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(font_medium(size)).color(color)
}

pub fn text_body(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(font_body(size)).color(color)
}

pub fn text_mono(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(font_mono(size)).color(color)
}

pub fn text_mono_medium(text: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(text).font(font_mono_medium(size)).color(color)
}
