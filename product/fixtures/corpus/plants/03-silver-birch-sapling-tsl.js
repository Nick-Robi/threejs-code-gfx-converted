import { buildPlantScene } from "../lib/builders_plants.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "03_silver_birch_sapling_tsl", "archetype": "tree", "seed": 681, "scale": 1.04, "useColors": true};
const PAL = {"tslPrimary": "scales", "tslSecondary": "roughClay", "tslAccent": "crystal", "primary": "#4f8a42", "secondary": "#d6d1c7", "accent": "#84cc16", "glow": "#d9f99d", "displaceAmp": 0.0, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildPlantScene(CFG, makeTslPalette(PAL));
}

export default createScene;
