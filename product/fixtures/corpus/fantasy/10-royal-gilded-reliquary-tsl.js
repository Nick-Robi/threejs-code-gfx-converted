import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "10_royal_gilded_reliquary_tsl", "archetype": "chest", "seed": 2130, "scale": 0.98};
const PAL = {"tslPrimary": "wood", "tslSecondary": "bark", "tslAccent": "rust", "primary": "#4d2b3a", "secondary": "#261c22", "accent": "#d4a838", "glow": "#facc15", "displaceAmp": 0.0, "scale": 5.2, "iridescence": 0.0};

export function createScene() {
  return buildFantasyScene(CFG, makeTslPalette(PAL));
}

export default createScene;
