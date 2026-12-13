import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "03_lionheart_kite_shield_tsl", "archetype": "shield", "seed": 2081, "scale": 1.04};
const PAL = {"tslPrimary": "lava", "tslSecondary": "concrete", "tslAccent": "crystal", "primary": "#274775", "secondary": "#383d45", "accent": "#d4a438", "glow": "#fde047", "displaceAmp": 0.014, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildFantasyScene(CFG, makeTslPalette(PAL));
}

export default createScene;
