pub mod spec;

use serde::{Deserialize, Serialize};
pub use spec::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FlagshipDesign {
    pub spec: FlagshipSpec,
    pub concept: String,
    pub model: String,
    pub summary: String,
}

pub fn draft_flagship(prompt: &str) -> Result<FlagshipDesign, String> {
    build_from_spec(&interpret_flagship(prompt))
}

pub fn build_from_spec(spec: &FlagshipSpec) -> Result<FlagshipDesign, String> {
    spec.validate()?;
    let body = match spec.category.as_str() {
        "character" => concat!(
            include_str!("character_body.js"),
            "\n",
            include_str!("character_hair.js"),
            "\n",
            include_str!("character_wardrobe.js")
        ),
        "building" => include_str!("world_building.js"),
        "vehicle" | "prop" => include_str!("world_vehicle_prop.js"),
        "material" => include_str!("material_3d.js"),
        _ => return Err("Unknown flagship category".into()),
    };
    let source = format!("{}\n{body}", include_str!("kit.js")).replace("\r\n", "\n");
    let json = serde_json::to_string(spec).map_err(|e| e.to_string())?;
    let module = |detail| {
        format!(
            "import * as THREE from \"three\";\nconst SPEC = {json};\nconst DETAILED = {detail};\n\n\
             {source}\nexport function createScene() {{\n  return buildFlagshipAsset(THREE, SPEC, DETAILED);\n}}\n"
        )
    };
    let concept = module(false);
    if concept.len() > 128 * 1024 {
        return Err("Flagship source exceeds 128 KiB".into());
    }
    Ok(FlagshipDesign {
        spec: spec.clone(),
        concept,
        model: module(true),
        summary: format!(
            "{} {} in {} lighting, {} style.",
            spec.preset.replace('_', " "),
            spec.category,
            spec.shading.lighting_mood,
            spec.art_style
        ),
    })
}

struct Brief(String);

impl Brief {
    fn has(&self, alternatives: &str) -> bool {
        alternatives
            .split('|')
            .any(|s| self.0.contains(&format!(" {s} ")))
    }

    fn select(&self, field: &mut String, options: &str, synonyms: &[(&str, &str)]) {
        if let Some(value) = options
            .split_ascii_whitespace()
            .find(|v| self.has(&v.replace('_', " ")))
        {
            *field = value.into();
        } else if let Some((_, value)) = synonyms.iter().find(|(words, _)| self.has(words)) {
            *field = (*value).into();
        }
    }

    fn subject(&self, real: bool) -> (&'static str, &'static str) {
        let person = self.has("character|avatar|person|woman|man|girl|boy|heroine|maiden|pilot|wearing|hair|humanoid|vrm|vanguard|realistic atelier");
        if !person {
            for &(category, preset, words) in SUBJECTS {
                if self.has(words) {
                    return (category, preset);
                }
            }
        }
        let preset = if real {
            "realistic_atelier"
        } else if self.has("shrine|maiden|miko") {
            "anime_shrine_maiden"
        } else {
            "anime_vanguard"
        };
        ("character", preset)
    }

    fn dress(&self, w: &mut Wardrobe) {
        self.select(
            &mut w.hair_style,
            HAIR,
            &[
                ("ponytail|pony tail", "high_ponytail"),
                ("pigtails|twintails", "twin_tails"),
                ("long hair|flowing|long locks", "long_flowing"),
                ("spiky|short hair", "short_spiky"),
                ("bob", "layered_bob"),
            ],
        );
        self.select(
            &mut w.headwear,
            HATS,
            &[("cat ears", "catears"), ("bow", "ribbon")],
        );
        let mut tops = self.0.clone();
        for negation in ["no", "without", "without a"] {
            for item in ["jacket", "tech jacket", "off shoulder jacket"] {
                tops = tops.replace(&format!(" {negation} {item} "), " ");
            }
        }
        let no_jacket = tops != self.0;
        Brief(tops).select(
            &mut w.top,
            TOPS,
            &[
                ("armor|armour", "cuirass"),
                ("crop top", "tactical_crop"),
                ("jacket", "tech_jacket"),
                ("jumper", "sweater"),
            ],
        );
        self.select(
            &mut w.outerwear,
            COATS,
            &[("coat|trench", "trench_coat"), ("cloak", "cape")],
        );
        self.select(
            &mut w.bottom,
            BOTTOMS,
            &[
                ("cargo|jeans|cargos", "cargo_pants"),
                ("trousers|pants", "slacks"),
                ("skirt", "pleated_skirt"),
            ],
        );
        self.select(
            &mut w.footwear,
            SHOES,
            &[("boots", "combat_boots"), ("trainers", "sneakers")],
        );
        self.select(
            &mut w.accessory,
            EXTRAS,
            &[("pouch", "thigh_pouch"), ("choker", "choker_belt")],
        );
        if self.has("bareheaded|no hat|without a hat|no headwear|no beret") {
            w.headwear = "none".into();
        }
        if no_jacket || self.has("no outerwear|no coat") {
            w.outerwear = "none".into();
        }
        if self.has("no accessories|no accessory|no pouch") {
            w.accessory = "none".into();
        }
    }

    fn customize(&self, s: &mut FlagshipSpec) {
        let tokens: Vec<_> = self.0.split_whitespace().collect();
        let p = &mut s.palette;
        let mut general = [&mut p.primary, &mut p.secondary].into_iter();
        for (i, token) in tokens.iter().enumerate() {
            let next = tokens.get(i + 1).copied().unwrap_or("");
            let prev = i.checked_sub(1).map_or("", |n| tokens[n]);
            if let Ok(n) = token.trim_end_matches(['m', 'c']).parse::<f32>() {
                if token.ends_with("cm") || next == "cm" {
                    s.height = (n / 100.).clamp(1.45, 2.10);
                } else if token.ends_with('m') || matches!(next, "m" | "meters" | "metres") {
                    s.height = n.clamp(1.45, 2.10);
                } else if matches!(next, "head" | "heads") || prev == "ratio" {
                    s.head_ratio = n.clamp(5.5, 8.);
                } else if prev == "seed" {
                    s.seed = token.parse().unwrap_or(s.seed);
                }
            }
            let color = match *token {
                "red" | "scarlet" | "crimson" => "#ce2c3c",
                "auburn" => "#9b3929",
                "pink" | "rose" => "#f195b0",
                "blue" | "sapphire" => "#2764bd",
                "gold" | "golden" => "#e4ac50",
                "black" | "ebony" => "#191923",
                "white" | "ivory" => "#fff8ed",
                "silver" | "gray" | "grey" => "#b4bccd",
                "teal" => "#1e938f",
                "turquoise" | "cyan" => "#37dfe7",
                "orange" => "#ef7731",
                "green" | "emerald" => "#248667",
                "purple" | "violet" => "#8150b1",
                "blonde" | "blond" => "#f3d799",
                "brown" | "brunette" => "#653829",
                "tan" | "olive" => "#bf825c",
                "dark" if next == "skin" => "#754335",
                v if v.len() == 7
                    && v.starts_with('#')
                    && v[1..].bytes().all(|b| b.is_ascii_hexdigit()) =>
                {
                    v
                }
                _ => continue,
            };
            match next {
                "hair" | "haired" | "bob" | "locks" | "ponytail" => p.hair = color.into(),
                "roots" => p.hair_root = color.into(),
                "eye" | "eyes" | "eyed" | "iris" => p.eye = color.into(),
                "skin" | "skinned" | "complexion" => p.skin = color.into(),
                "trim" | "accents" | "accent" => p.accent = color.into(),
                _ if matches!(*token, "blonde" | "blond" | "brunette") => p.hair = color.into(),
                _ => *general.next().unwrap_or(&mut p.accent) = color.into(),
            }
        }
    }
}

pub fn interpret_flagship(prompt: &str) -> FlagshipSpec {
    let words = prompt.to_lowercase().replace(
        |c: char| !c.is_ascii_alphanumeric() && c != '#' && c != '.',
        " ",
    );
    let tokens = words.split_whitespace().map(|s| s.trim_matches('.'));
    let brief = Brief(format!(" {} ", tokens.collect::<Vec<_>>().join(" ")));
    let real = brief.has("realistic|photorealistic|realism|lifelike|naturalistic");
    let (category, preset) = brief.subject(real);
    let mut s = FlagshipSpec {
        category: category.into(),
        preset: preset.into(),
        seed: prompt.bytes().fold(2166136261u32, |h, b| {
            (h ^ u32::from(b)).wrapping_mul(16777619)
        }),
        ..FlagshipSpec::default()
    };
    if real || (category != "character" && !brief.has("anime")) {
        s.art_style = if real { "realistic" } else { "stylized" }.into();
        s.shading.outline_width = 0.;
        s.shading.anime_face_normals = 0.;
    }
    let colors = match preset {
        "cyber_shrine" => Some(["#9f2b2d", "#243e59", "#e5b95b"]),
        "cutaway_brick" => Some(["#af5034", "#c4a484", "#e9ad74"]),
        "forest_floor" => Some(["#817567", "#4d3025", "#729139"]),
        "mossy_cobblestone" => Some(["#5c666d", "#2c2722", "#66853c"]),
        _ if s.art_style != "anime" => Some(["#185066", "#202839", "#f5b55c"]),
        _ => None,
    };
    if let Some(colors) = colors {
        let p = &mut s.palette;
        [p.primary, p.secondary, p.accent] = colors.map(str::to_owned);
    }
    if real {
        s.height = 1.75;
        s.head_ratio = 7.5;
        s.palette.hair = "#583527".into();
        s.palette.hair_root = "#261916".into();
        s.palette.eye = "#538983".into();
        s.palette.skin = "#db9d80".into();
        s.wardrobe = Wardrobe {
            hair_style: "wolf_cut".into(),
            headwear: "none".into(),
            top: "blazer".into(),
            bottom: "slacks".into(),
            outerwear: "none".into(),
            footwear: "loafers".into(),
            accessory: "none".into(),
        };
        s.physics.cloth_preset = "cotton".into();
    } else if brief.has("stylized|stylised|cartoon") {
        s.art_style = "stylized".into();
    }
    if preset == "anime_shrine_maiden" {
        s.wardrobe.hair_style = "long_flowing".into();
        s.wardrobe.headwear = "ribbon".into();
        s.wardrobe.top = "blazer".into();
        s.wardrobe.outerwear = "cape".into();
        s.wardrobe.bottom = "pleated_skirt".into();
        s.wardrobe.accessory = "none".into();
        s.palette.primary = "#ae263a".into();
        s.palette.hair = "#302339".into();
        s.palette.hair_root = "#171429".into();
        s.physics.cloth_preset = "silk".into();
    }
    brief.dress(&mut s.wardrobe);
    brief.select(
        &mut s.build,
        BUILDS,
        &[("muscular|strong", "athletic"), ("lean|slender", "slim")],
    );
    brief.select(&mut s.physics.cloth_preset, spec::CLOTH, &[]);
    brief.select(
        &mut s.shading.lighting_mood,
        spec::LIGHT,
        &[
            ("neon|cyberpunk", "neon_rim"),
            ("dusk|golden hour", "sunset"),
        ],
    );
    brief.select(
        &mut s.world_variant,
        "weathered gilded winter overgrown",
        &[("ancient|ruined", "weathered")],
    );
    if brief.has("tall") {
        s.height = 1.88;
    }
    if brief.has("petite") {
        s.height = 1.54;
    }
    if brief.has("narrow waist|slim waist") {
        s.proportions.waist = 0.87;
    }
    if brief.has("wide hips") {
        s.proportions.hip = 1.12;
    }
    if brief.has("broad shoulders") {
        s.proportions.shoulder = 1.09;
    }
    if brief.has("wide chest") {
        s.proportions.chest = 1.12;
    }
    if brief.has("windy|windswept") {
        s.physics.wind = [2.5, 0.1, -0.7];
    }
    brief.customize(&mut s);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routes_and_customizes() {
        for (prompt, expected) in [
            ("A flying vintage fighter", "vintage_fighter"),
            ("cyber shrine at night", "cyber_shrine"),
            ("a shrine maiden", "anime_shrine_maiden"),
            ("ornate lantern", "ornate_lantern"),
            ("hero prop ornate lantern", "ornate_lantern"),
            ("hero building cyber shrine", "cyber_shrine"),
            ("hero vehicle gt hypercar", "gt_hypercar"),
            ("sci-fi hull tile", "scifi_hull"),
        ] {
            let d = draft_flagship(prompt).unwrap();
            assert_eq!(d.spec.preset, expected);
            assert_eq!(
                d.concept.replace("DETAILED = false", "DETAILED = true"),
                d.model
            );
        }
        for (prompt, colors) in [
            ("cyber shrine", ["#9f2b2d", "#243e59", "#e5b95b"]),
            ("mossy cobblestone", ["#5c666d", "#2c2722", "#66853c"]),
            ("blue shrine red trim", ["#2764bd", "#243e59", "#ce2c3c"]),
            ("red blue green cobbles", ["#ce2c3c", "#2764bd", "#248667"]),
        ] {
            let p = interpret_flagship(prompt).palette;
            assert_eq!([p.primary, p.secondary, p.accent], colors);
        }
        let s =
            interpret_flagship("Realistic 182cm pilot with blue eyes, red hair and a leather vest");
        assert_eq!((s.height, s.head_ratio), (1.82, 7.5));
        assert_eq!(s.palette.hair, "#ce2c3c");
        assert_eq!(s.wardrobe.outerwear, "vest");
        assert_eq!(s.physics.cloth_preset, "leather");
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(s, serde_json::from_str(&json).unwrap());
    }

    #[test]
    fn rejects_invalid_inputs() {
        let mut s = FlagshipSpec::default();
        s.physics.wind[0] = f32::NAN;
        assert!(build_from_spec(&s).is_err());
        s.physics.wind[0] = 0.;
        s.wardrobe.top = "unknown".into();
        assert!(build_from_spec(&s).is_err());
    }
}
