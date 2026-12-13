import { buildPlantScene } from "../lib/builders_plants.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "04_alpine_spruce_conifer_tsl", "archetype": "tree", "seed": 688, "scale": 1.1, "useColors": true};
const PAL = {"tslPrimary": "bricks", "tslSecondary": "romanPaving", "tslAccent": "patinaBronze", "primary": "#1f4f38", "secondary": "#3e2e22", "accent": "#3b7a57", "glow": "#86efac", "displaceAmp": 0.0, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildPlantScene(CFG, makeTslPalette(PAL));
}

export default createScene;
