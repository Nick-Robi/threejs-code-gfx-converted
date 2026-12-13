import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "01_runic_greatsword_frost_tsl", "archetype": "sword", "seed": 2067, "scale": 0.92};
const PAL = {"tslPrimary": "foliage", "tslSecondary": "bark", "tslAccent": "wood", "primary": "#94a3b8", "secondary": "#2b2522", "accent": "#c89b3c", "glow": "#38bdf8", "displaceAmp": 0.0, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildFantasyScene(CFG, makeTslPalette(PAL));
}

export default createScene;
