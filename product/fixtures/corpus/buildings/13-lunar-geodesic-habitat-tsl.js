import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "13_lunar_geodesic_habitat_tsl", "archetype": "dome", "seed": 1311, "scale": 0.92};
const PAL = {"tslPrimary": "wood", "tslSecondary": "bark", "tslAccent": "rust", "primary": "#cbd5e1", "secondary": "#475569", "accent": "#ea580c", "glow": "#38bdf8", "displaceAmp": 0.0, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildBuildingScene(CFG, makeTslPalette(PAL));
}

export default createScene;
