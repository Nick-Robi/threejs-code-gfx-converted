#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShadingMode {
    PbrNeutral = 0,
    Wireframe = 1,
    WorldNormal = 2,
    FlatClay = 3,
    MToonCel = 4,
    PomHexTile = 5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LightingPreset {
    Studio = 0,
    Daylight = 1,
    Sunset = 2,
    Night = 3,
    Neon = 4,
}

impl LightingPreset {
    pub const ALL: [Self; 5] = [Self::Studio, Self::Daylight, Self::Sunset, Self::Night, Self::Neon];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Studio => "Studio",
            Self::Daylight => "Daylight",
            Self::Sunset => "Sunset",
            Self::Night => "Night",
            Self::Neon => "Neon",
        }
    }

    pub const fn clear_color(self) -> [f64; 4] {
        match self {
            Self::Studio => [0.043, 0.055, 0.078, 1.0],
            Self::Daylight => [0.180, 0.280, 0.440, 1.0],
            Self::Sunset => [0.160, 0.090, 0.140, 1.0],
            Self::Night => [0.015, 0.022, 0.048, 1.0],
            Self::Neon => [0.032, 0.018, 0.058, 1.0],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportRenderParams {
    pub shading_mode: ShadingMode,
    pub lighting_preset: LightingPreset,
    pub show_grid: bool,
    pub show_skeleton_xray: bool,
    pub show_physics_overlay: bool,
    pub xray_opacity: f32,
    pub rim_strength: f32,
    pub outline_strength: f32,
    pub outline_width_mm: f32,
    pub exposure: f32,
    pub clear_color: [f64; 4],
}

impl Default for ViewportRenderParams {
    fn default() -> Self {
        Self {
            shading_mode: ShadingMode::PbrNeutral,
            lighting_preset: LightingPreset::Studio,
            show_grid: true,
            show_skeleton_xray: false,
            show_physics_overlay: false,
            xray_opacity: 0.92,
            rim_strength: 1.0,
            outline_strength: 0.,
            outline_width_mm: 0.,
            exposure: 1.0,
            clear_color: LightingPreset::Studio.clear_color(),
        }
    }
}
