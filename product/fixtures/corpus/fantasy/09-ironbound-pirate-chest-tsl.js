import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "09_ironbound_pirate_chest_tsl", "archetype": "chest", "seed": 2123, "scale": 0.92};
const PAL = {"tslPrimary": "marble", "tslSecondary": "bricks", "tslAccent": "patinaBronze", "primary": "#6b4426", "secondary": "#2e241c", "accent": "#b88a32", "glow": "#fde047", "displaceAmp": 0.0, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildFantasyScene(CFG, makeTslPalette(PAL));
}

export default createScene;
