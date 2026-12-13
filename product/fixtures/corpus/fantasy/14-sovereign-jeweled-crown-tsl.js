import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "14_sovereign_jeweled_crown_tsl", "archetype": "crown", "seed": 2158, "scale": 0.98};
const PAL = {"tslPrimary": "crystal", "tslSecondary": "concrete", "tslAccent": "lava", "primary": "#c9982c", "secondary": "#4c1d24", "accent": "#e5b842", "glow": "#f43f5e", "displaceAmp": 0.018, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildFantasyScene(CFG, makeTslPalette(PAL));
}

export default createScene;
