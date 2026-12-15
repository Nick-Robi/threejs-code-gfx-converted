use serde::{Deserialize, Serialize};

const STARTERS: &str = "Choose one local starter. Try a tall slim teal explorer with a backpack, a short broad red pilot with a hat, an orange backpack, a blue sports car or a green industrial workshop. Use a custom design for other subjects.";
const COLORS: &str = "Use up to two colors, primary then accent. Choose teal, red, orange, blue, green, yellow, gold, purple, pink, white, black, gray, silver, brown or #rrggbb.";
const DEFAULT_HEIGHT: f64 = 1.8;
const CHARACTER_ONLY: &str = "Only characters support height and build choices.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Kind {
    Character,
    Prop,
    Vehicle,
    Environment,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Spec {
    pub kind: Kind,
    primary: String,
    accent: String,
    height: f64,
    build: String,
    accessory: String,
    style: String,
    seed: u32,
}

impl Spec {
    pub fn read(json: &str) -> Result<Self, String> {
        if json.len() > 1024
            || json.contains(['\n', '\r', '\u{2028}', '\u{2029}'])
            || !json.trim().starts_with('{')
            || !json.trim().ends_with('}')
        {
            return Err("Keep SPEC as one JSON object of at most 1024 bytes.".into());
        }
        let spec: Self = serde_json::from_str(json).map_err(|_| {
            "Invalid SPEC. Keep all eight fields, a numeric height and a seed from 0 to 4294967295."
        })?;
        spec.check()?;
        Ok(spec)
    }

    fn check(&self) -> Result<(), String> {
        if !hex_color(&self.primary) || !hex_color(&self.accent) {
            return Err("Set primary and accent to six-digit #rrggbb colors.".into());
        }
        if !(1.3..=2.3).contains(&self.height) {
            return Err("Keep height between 1.3 and 2.3 metres.".into());
        }
        if !matches!(self.build.as_str(), "regular" | "slim" | "broad") {
            return Err("Choose a regular, slim or broad build.".into());
        }
        if self.kind != Kind::Character
            && (self.height != DEFAULT_HEIGHT || self.build != "regular")
        {
            return Err(CHARACTER_ONLY.into());
        }
        let style = self.style.as_str();
        let accessory = self.accessory.as_str();
        let valid = match self.kind {
            Kind::Character => {
                matches!(style, "explorer" | "pilot" | "character")
                    && matches!(accessory, "none" | "backpack" | "hat")
            }
            Kind::Prop => matches!(accessory, "backpack" | "hat") && style == accessory,
            Kind::Vehicle => style == "sports" && accessory == "none",
            Kind::Environment => style == "industrial" && accessory == "none",
        };
        if !valid {
            return Err("Match style to kind. Use explorer, pilot or character for people, backpack or hat for both prop fields, sports for vehicles and industrial for rooms. Only people can wear an accessory.".into());
        }
        Ok(())
    }

    pub fn summary(&self) -> String {
        let subject = match self.kind {
            Kind::Character => {
                let mut description = format!("{} m {} {}", self.height, self.build, self.style);
                if self.accessory != "none" {
                    description.push_str(&format!(" with a {}", self.accessory));
                }
                description
            }
            Kind::Prop => format!("standalone {}", self.accessory),
            Kind::Vehicle => "sports car".into(),
            Kind::Environment => "industrial workshop".into(),
        };
        format!(
            "Local {subject}. Primary {} with {} accents. Edit the SPEC line to revise.",
            self.primary, self.accent
        )
    }
}

fn hex_color(word: &str) -> bool {
    word.len() == 7 && word.starts_with('#') && word[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn color(word: &str) -> Option<&str> {
    Some(match word {
        "teal" => "#147e80",
        "red" => "#b83532",
        "orange" => "#e47627",
        "blue" => "#2563bc",
        "green" => "#477d58",
        "yellow" => "#f1c84b",
        "gold" => "#dba442",
        "purple" => "#7852a3",
        "pink" => "#df779a",
        "white" => "#ebe8dc",
        "black" => "#1b2130",
        "gray" | "grey" => "#78828b",
        "silver" => "#b4bdc9",
        "brown" => "#80513a",
        word if hex_color(word) => word,
        _ => return None,
    })
}

fn choose<T: PartialEq>(slot: &mut Option<T>, value: T, message: &str) -> Result<(), String> {
    if slot.as_ref().is_some_and(|existing| existing != &value) {
        return Err(message.into());
    }
    *slot = Some(value);
    Ok(())
}

fn metres(word: &str) -> Result<f64, String> {
    let (number, scale) = match word.strip_suffix("cm") {
        Some(cm) => (cm, 100.0),
        None => (
            word.strip_suffix('m').ok_or("Use metres or centimetres.")?,
            1.0,
        ),
    };
    let value = number
        .parse::<f64>()
        .map_err(|_| "Use a height like 1.8m or 180cm.")?;
    Ok(value / scale)
}

pub(super) fn interpret(prompt: &str) -> Result<Spec, String> {
    if prompt.len() > 2048 || super::invalid_text(prompt) {
        return Err("Use a text prompt of at most 2048 bytes without control characters.".into());
    }
    let text = prompt
        .trim()
        .trim_end_matches(['.', '!', '?'])
        .to_ascii_lowercase();
    let (mut kind, mut style, mut accessory) = (None, None, None);
    let (mut build, mut height) = (None, None);
    let mut palette = Vec::new();
    let one_height = "Choose one height, short, tall or a value like 1.8m.";
    for word in text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
    {
        match word {
            "a" | "an" | "the" | "create" | "make" | "design" | "with" | "and" | "wearing"
            | "carrying" | "in" | "accent" | "accents" | "trim" => {}
            "character" | "person" | "humanoid" | "human" => {
                choose(&mut kind, Kind::Character, STARTERS)?
            }
            "explorer" | "pilot" => {
                choose(&mut kind, Kind::Character, STARTERS)?;
                choose(&mut style, word, STARTERS)?;
            }
            "prop" => choose(&mut kind, Kind::Prop, STARTERS)?,
            "hat" | "backpack" => choose(&mut accessory, word, "Choose a backpack or a hat.")?,
            "car" | "vehicle" => choose(&mut kind, Kind::Vehicle, STARTERS)?,
            "room" | "workshop" | "environment" => choose(&mut kind, Kind::Environment, STARTERS)?,
            "sports" => choose(&mut style, "sports", STARTERS)?,
            "industrial" | "abandoned" => choose(&mut style, "industrial", STARTERS)?,
            "slim" | "regular" | "broad" => choose(
                &mut build,
                word,
                "Choose one build, slim, regular or broad.",
            )?,
            "short" => choose(&mut height, 1.58, one_height)?,
            "tall" => choose(&mut height, 1.96, one_height)?,
            word if word.starts_with(|c: char| c.is_ascii_digit()) && word.ends_with('m') => {
                choose(&mut height, metres(word)?, one_height)?;
            }
            word => {
                let rgb = color(word)
                    .ok_or_else(|| format!("Unsupported local wording. {STARTERS} {COLORS}"))?;
                if palette.len() == 2 {
                    return Err(COLORS.into());
                }
                palette.push(rgb);
            }
        }
    }
    let kind = kind.or(accessory.map(|_| Kind::Prop)).ok_or(STARTERS)?;
    if kind != Kind::Character && (height.is_some() || build.is_some()) {
        return Err(CHARACTER_ONLY.into());
    }
    let accessory = accessory.unwrap_or("none");
    let (default_style, base, highlight) = match kind {
        Kind::Character => ("character", "#147e80", "#edab4b"),
        Kind::Prop => (accessory, "#e47627", "#283947"),
        Kind::Vehicle => ("sports", "#2563bc", "#f6b542"),
        Kind::Environment => ("industrial", "#477d58", "#ec9f42"),
    };
    let spec = Spec {
        kind,
        primary: palette.first().copied().unwrap_or(base).into(),
        accent: palette.get(1).copied().unwrap_or(highlight).into(),
        height: height.unwrap_or(DEFAULT_HEIGHT),
        build: build.unwrap_or("regular").into(),
        accessory: accessory.into(),
        style: style.unwrap_or(default_style).into(),
        seed: 1337,
    };
    spec.check()?;
    Ok(spec)
}
