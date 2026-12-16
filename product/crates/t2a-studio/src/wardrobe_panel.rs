use std::ops::RangeInclusive;
use egui::{Color32, ComboBox, Slider, Ui};
use t2a_ir::flagship::{FlagshipSpec, Palette};

use crate::backend::StudioBackend;
use crate::creator_pane::{heading, refresh};
use crate::creator_state::PARTS;
use crate::icons::IconKind;
use crate::theme::palette_for;
use crate::StudioState;

fn pretty(token: &str) -> String {
    let mut label = token.replace('_', " ");
    if let Some(first) = label.get_mut(..1) { first.make_ascii_uppercase(); }
    label
}

pub(crate) fn choices(ui: &mut Ui, label: &str, current: &mut String, items: &str) {
    ui.horizontal(|ui| {
        ui.allocate_ui(egui::vec2(72., 21.), |ui| { ui.set_min_width(72.); ui.label(label); });
        ComboBox::from_id_salt(label).width(ui.available_width()).truncate()
            .selected_text(pretty(current)).show_ui(ui, |ui| {
                for item in items.split_ascii_whitespace() {
                    ui.selectable_value(current, item.into(), pretty(item));
                }
            });
    });
}

pub(crate) fn slide(ui: &mut Ui, label: &str, value: &mut f32, range: RangeInclusive<f32>) {
    ui.horizontal(|ui| {
        ui.allocate_ui(egui::vec2(76., 19.), |ui| { ui.set_min_width(76.); ui.label(label); });
        ui.spacing_mut().slider_width = (ui.available_width() - 60.).max(44.);
        let decimals = if *range.end() > 100. { 0 } else { 2 };
        ui.add(Slider::new(value, range).fixed_decimals(decimals));
    });
}

fn anatomy(ui: &mut Ui, spec: &mut FlagshipSpec) {
    let mut cm = spec.height * 100.;
    slide(ui, "Height · cm", &mut cm, 145.0..=210.0);
    if cm != spec.height * 100. { spec.height = cm / 100.; }
    slide(ui, "Heads", &mut spec.head_ratio, 5.5..=8.);
    choices(ui, "Build", &mut spec.build, "slim athletic regular broad");
    let p = &mut spec.proportions;
    for (label, value) in [("Waist", &mut p.waist), ("Hips", &mut p.hip),
        ("Chest", &mut p.chest), ("Shoulder", &mut p.shoulder)] {
        slide(ui, label, value, 0.75..=1.30);
    }
}

fn outfits(ui: &mut Ui, spec: &mut FlagshipSpec) {
    let w = &mut spec.wardrobe;
    choices(ui, "Hair style", &mut w.hair_style, "layered_bob long_flowing twin_tails high_ponytail wolf_cut short_spiky");
    choices(ui, "Headwear", &mut w.headwear, "none beret cap headphones ribbon catears");
    choices(ui, "Top", &mut w.top, "tactical_crop blazer hoodie tech_jacket cuirass sweater");
    choices(ui, "Outerwear", &mut w.outerwear, "none off_shoulder_jacket cape trench_coat vest");
    choices(ui, "Bottom", &mut w.bottom, "asymmetric_pleated_skirt pleated_skirt cargo_pants slacks shorts");
    choices(ui, "Footwear", &mut w.footwear, "sneakers combat_boots loafers greaves");
    choices(ui, "Accessory", &mut w.accessory, "none thigh_pouch backpack katana choker_belt");
}

pub(crate) fn rgb(input: &str) -> Option<[u8; 3]> {
    let hex = input.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|v| v.is_ascii_hexdigit()) { return None; }
    let [_, r, g, b] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

pub(crate) fn swatches(ui: &mut Ui, values: &[&str]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.;
        for value in values {
            if let Some([r,g,b]) = rgb(value) {
                let (rect, response) = ui.allocate_exact_size(egui::vec2(24., 16.), egui::Sense::click());
                ui.painter().rect_filled(rect, 3., Color32::from_rgb(r,g,b));
                if response.on_hover_text(format!("Copy {value}")).clicked() { ui.ctx().copy_text(value.to_string()); }
            }
        }
    });
}

pub(crate) fn strip(ui: &mut Ui, p: &Palette, character: bool) {
    let colors = [&*p.primary, &p.secondary, &p.accent, &p.hair, &p.eye, &p.skin, &p.outline];
    swatches(ui, &colors[..if character { 7 } else { 3 }]);
}

fn colors(ui: &mut Ui, state: &mut StudioState, character: bool) {
    let fail = palette_for(state.theme_grade).fail;
    let p = &mut state.creator.spec.palette;
    strip(ui, p, character);
    ui.horizontal_wrapped(|ui| {
        for (name, values) in [
            ("Vanguard", ["#364679", "#f7f3ee", "#cf3540", "#c63c34", "#ec3935", "#731e2b"]),
            ("Jade", ["#173e40", "#ede2be", "#e7994e", "#182e34", "#40b695", "#131c25"]),
            ("Orchid", ["#483968", "#ebdefc", "#f07b99", "#c0a3ef", "#835ab8", "#573878"]),
        ] {
            if ui.small_button(name).clicked() {
                [p.primary, p.secondary, p.accent, p.hair, p.eye, p.hair_root] = values.map(String::from);
                state.creator.colors.clear();
            }
        }
    });
    for (i, (label, hex)) in [
        ("Primary", &mut p.primary), ("Secondary", &mut p.secondary), ("Accent", &mut p.accent),
        ("Hair", &mut p.hair), ("Roots", &mut p.hair_root), ("Eye", &mut p.eye),
        ("Skin", &mut p.skin), ("Outline", &mut p.outline),
    ].into_iter().enumerate() {
        if !character && i > 2 { break; }
        ui.horizontal(|ui| {
            ui.allocate_ui(egui::vec2(72., 20.), |ui| { ui.set_min_width(72.); ui.label(label); });
            let mut color = rgb(hex).unwrap_or_default();
            let draft = state.creator.colors.entry(label.into()).or_insert_with(|| hex.clone());
            if ui.color_edit_button_srgb(&mut color).changed() {
                let [r,g,b] = color;
                *draft = format!("#{r:02x}{g:02x}{b:02x}");
            }
            let invalid = rgb(draft).is_none();
            let mut field = egui::TextEdit::singleline(draft).desired_width(73.).char_limit(7);
            if invalid { field = field.text_color(fail); }
            let edit = ui.add(field);
            if rgb(draft).is_some() { hex.clone_from(draft); }
            else if edit.lost_focus() { draft.clone_from(hex); }
            else { edit.on_hover_text("Enter a color in #rrggbb format"); }
        });
    }
}

pub fn show(ui: &mut Ui, state: &mut StudioState, backend: &StudioBackend) {
    if !state.is_creator_source() {
        ui.label("Generate a design to customize its parts and colors.");
        if ui.button("Open Create").clicked() { crate::creator_pane::open(state); }
        return;
    }
    let before = state.creator.spec.clone();
    let character = before.category == "character";
    ui.spacing_mut().item_spacing = egui::vec2(5., 5.);
    ui.add_enabled_ui(state.can_generate(), |ui| {
        heading(ui, state, IconKind::SparkPreset, "Art style");
        ui.horizontal_wrapped(|ui| {
            for label in ["Anime", "Realistic", "Stylized"] {
                if ui.selectable_value(&mut state.creator.spec.art_style, label.to_lowercase(), label).changed() {
                    let s = &mut state.creator.spec.shading;
                    (s.anime_face_normals, s.outline_width) = if label == "Anime" { (0.86, 0.0011) } else { (0., 0.) };
                }
            }
        });
        ui.separator();
        if character {
            heading(ui, state, IconKind::Skeleton, "Anatomy");
            anatomy(ui, &mut state.creator.spec);
            ui.separator();
            heading(ui, state, IconKind::SceneTree, "Wardrobe");
            outfits(ui, &mut state.creator.spec);
        } else {
            heading(ui, state, IconKind::Cube, "Surface");
            choices(ui, "Finish", &mut state.creator.spec.world_variant, "standard weathered gilded winter overgrown");
            ui.horizontal(|ui| {
                ui.label("Seed");
                ui.add(egui::DragValue::new(&mut state.creator.spec.seed));
            });
        }
        ui.separator();
        heading(ui, state, IconKind::UvGrid, "Palette");
        colors(ui, state, character);
    });
    if state.creator.spec != before {
        refresh(state, backend, state.creator.spec.art_style != before.art_style);
    }
    if character {
        ui.separator();
        heading(ui, state, IconKind::Grid, "Visible in preview");
        ui.columns(2, |cols| {
            for (i, part) in PARTS.iter().enumerate() {
                cols[i % 2].checkbox(state.creator.part_visibility.entry(part.to_string()).or_default(), *part);
            }
        });
    }
}
