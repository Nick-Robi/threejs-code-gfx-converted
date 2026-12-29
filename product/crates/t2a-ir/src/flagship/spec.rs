use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FlagshipSpec {
    pub category: String,
    pub art_style: String,
    pub preset: String,
    pub height: f32,
    pub head_ratio: f32,
    pub build: String,
    pub proportions: Proportions,
    pub palette: Palette,
    pub wardrobe: Wardrobe,
    pub physics: Physics,
    pub shading: Shading,
    pub world_variant: String,
    pub seed: u32,
}

impl Default for FlagshipSpec {
    fn default() -> Self {
        Self {
            category: "character".into(),
            art_style: "anime".into(),
            preset: "anime_vanguard".into(),
            height: 1.68,
            head_ratio: 6.55,
            build: "regular".into(),
            proportions: Proportions::default(),
            palette: Palette::default(),
            wardrobe: Wardrobe::default(),
            physics: Physics::default(),
            shading: Shading::default(),
            world_variant: "standard".into(),
            seed: 1337,
        }
    }
}

macro_rules! record {
    ($name:ident { $($key:ident: $ty:ty = $value:expr),+ $(,)? }) => {
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(default, deny_unknown_fields)]
        pub struct $name {
            $(pub $key: $ty),+
        }

        impl Default for $name {
            fn default() -> Self {
                Self { $($key: $value),+ }
            }
        }
    };
}

record!(Proportions {
    waist: f32 = 1.0,
    hip: f32 = 1.0,
    chest: f32 = 1.0,
    shoulder: f32 = 1.0,
});

record!(Palette {
    primary: String = "#364679".into(),
    secondary: String = "#f7f3ee".into(),
    accent: String = "#cf3540".into(),
    hair: String = "#c63c34".into(),
    hair_root: String = "#731e2b".into(),
    eye: String = "#ec3935".into(),
    skin: String = "#ffdfd5".into(),
    outline: String = "#291524".into(),
});

record!(Wardrobe {
    hair_style: String = "layered_bob".into(),
    headwear: String = "beret".into(),
    top: String = "tactical_crop".into(),
    outerwear: String = "off_shoulder_jacket".into(),
    bottom: String = "asymmetric_pleated_skirt".into(),
    footwear: String = "sneakers".into(),
    accessory: String = "thigh_pouch".into(),
});

record!(Physics {
    hair_stiffness: f32 = 0.46,
    hair_drag: f32 = 0.24,
    cloth_preset: String = "pleated".into(),
    jiggle_elasticity: f32 = 0.16,
    wind: [f32; 3] = [0.2, 0.0, -0.15],
});

record!(Shading {
    anime_face_normals: f32 = 0.86,
    outline_width: f32 = 0.0011,
    lighting_mood: String = "studio".into(),
});

pub(super) const HAIR: &str =
    "layered_bob long_flowing twin_tails high_ponytail wolf_cut short_spiky";
pub(super) const HATS: &str = "beret cap headphones ribbon catears";
pub(super) const TOPS: &str = "tactical_crop blazer hoodie tech_jacket cuirass sweater";
pub(super) const COATS: &str = "off_shoulder_jacket cape trench_coat vest";
pub(super) const BOTTOMS: &str = "asymmetric_pleated_skirt pleated_skirt cargo_pants slacks shorts";
pub(super) const SHOES: &str = "sneakers combat_boots loafers greaves";
pub(super) const EXTRAS: &str = "thigh_pouch backpack katana choker_belt";
pub(super) const CLOTH: &str = "silk cotton denim leather pleated";
pub(super) const LIGHT: &str = "daylight sunset night neon_rim studio";
pub(super) const BUILDS: &str = "slim athletic regular broad";

fn choice(value: &str, options: &str, optional: bool) -> Result<(), String> {
    if options.split_ascii_whitespace().any(|v| v == value) || optional && value == "none" {
        return Ok(());
    }
    Err(format!("Invalid choice {value}. Expected one of {options}"))
}

fn range(name: &str, value: f32, low: f32, high: f32) -> Result<(), String> {
    if !(low..=high).contains(&value) {
        return Err(format!("{name} must be within {low}..={high}"));
    }
    Ok(())
}

impl FlagshipSpec {
    pub fn validate(&self) -> Result<(), String> {
        choice(
            &self.category,
            "character building vehicle prop material",
            false,
        )?;
        let category = match self.preset.as_str() {
            "anime_vanguard" | "anime_shrine_maiden" | "realistic_atelier" => Some("character"),
            _ => SUBJECTS.iter()
                .find(|(_, preset, _)| *preset == self.preset)
                .map(|(category, _, _)| *category),
        };
        if let Some(expected) = category {
            if expected != self.category {
                return Err(format!("Preset {} requires category {expected}", self.preset));
            }
        }
        choice(&self.art_style, "anime realistic stylized", false)?;
        choice(&self.build, BUILDS, false)?;
        for token in [&self.preset, &self.world_variant] {
            if token.is_empty()
                || token.len() > 64
                || !token
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            {
                return Err("Use a short preset and world variant identifier".into());
            }
        }
        range("height", self.height, 1.45, 2.10)?;
        range("head_ratio", self.head_ratio, 5.5, 8.0)?;
        let body = &self.proportions;
        for ratio in [body.waist, body.hip, body.chest, body.shoulder] {
            range("proportion", ratio, 0.75, 1.3)?;
        }
        let p = &self.palette;
        for color in [
            &p.primary,
            &p.secondary,
            &p.accent,
            &p.hair,
            &p.hair_root,
            &p.eye,
            &p.skin,
            &p.outline,
        ] {
            if color.len() != 7
                || !color.starts_with('#')
                || !color.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
            {
                return Err("Use #rrggbb colors".into());
            }
        }
        let w = &self.wardrobe;
        choice(&w.hair_style, HAIR, false)?;
        choice(&w.headwear, HATS, true)?;
        choice(&w.top, TOPS, false)?;
        choice(&w.outerwear, COATS, true)?;
        choice(&w.bottom, BOTTOMS, false)?;
        choice(&w.footwear, SHOES, false)?;
        choice(&w.accessory, EXTRAS, true)?;
        let physics = &self.physics;
        choice(&physics.cloth_preset, CLOTH, false)?;
        range("hair stiffness", physics.hair_stiffness, 0., 1.)?;
        range("hair drag", physics.hair_drag, 0., 1.)?;
        range("jiggle elasticity", physics.jiggle_elasticity, 0., 1.)?;
        if !physics.wind.iter().all(|v| v.is_finite()) {
            return Err("Use finite wind components".into());
        }
        choice(&self.shading.lighting_mood, LIGHT, false)?;
        range(
            "face normal transfer",
            self.shading.anime_face_normals,
            0.,
            1.,
        )?;
        range("outline width", self.shading.outline_width, 0., 0.008)
    }
}

pub(super) const SUBJECTS: &[(&str, &str, &str)] = &[
    (
        "material",
        "forest_floor",
        "forest floor|leaf litter|woodland|soil",
    ),
    (
        "material",
        "cutaway_brick",
        "brick|bricks|brickwork|masonry",
    ),
    (
        "material",
        "scifi_hull",
        "hull|sci fi panels|scifi panels|paneling",
    ),
    ("material", "anime_plaid", "plaid|tartan|weave"),
    (
        "material",
        "mossy_cobblestone",
        "cobblestone|cobblestones|cobble|cobbles|tile|texture|material",
    ),
    (
        "vehicle",
        "mecha_strider",
        "mecha|mech|strider|walker|robot",
    ),
    (
        "vehicle",
        "vintage_fighter",
        "airplane|plane|jet|aircraft|biplane|fighter|warbird",
    ),
    (
        "vehicle",
        "gt_hypercar",
        "car|automobile|vehicle|hypercar|sports car|supercar|coupe|racer|gt",
    ),
    (
        "building",
        "gothic_sanctuary",
        "gothic|cathedral|sanctuary|church|chapel|castle",
    ),
    (
        "building",
        "japanese_pavilion",
        "pavilion|pagoda|ryokan|traditional shrine|temple",
    ),
    ("building", "cyber_shrine", "shrine|torii"),
    (
        "building",
        "modern_atelier",
        "building|house|villa|atelier|architecture|studio building|tower|cabin|home",
    ),
    (
        "prop",
        "katana_rack",
        "katana rack|sword stand|katana|sword rack",
    ),
    ("prop", "ornate_lantern", "prop|lantern|lamp|light fixture"),
];
