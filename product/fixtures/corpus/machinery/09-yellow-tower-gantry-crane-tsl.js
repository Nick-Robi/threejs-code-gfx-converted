import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "09_yellow_tower_gantry_crane_tsl", "archetype": "crane", "seed": 1843, "scale": 0.92};
const PAL = {"tslPrimary": "rust", "tslSecondary": "concrete", "tslAccent": "patinaBronze", "primary": "#d9a21b", "secondary": "#31363f", "accent": "#b82c24", "glow": "#fde047", "displaceAmp": 0.0, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildMachineryScene(CFG, makeTslPalette(PAL));
}

export default createScene;
