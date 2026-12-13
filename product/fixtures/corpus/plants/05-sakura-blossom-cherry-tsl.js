import { buildPlantScene } from "../lib/builders_plants.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "05_sakura_blossom_cherry_tsl", "archetype": "tree", "seed": 695, "scale": 0.92, "useColors": true};
const PAL = {"tslPrimary": "crystal", "tslSecondary": "concrete", "tslAccent": "lava", "primary": "#e69cb5", "secondary": "#4f372d", "accent": "#f472b6", "glow": "#fbcfe8", "displaceAmp": 0.018, "scale": 5.2, "iridescence": 0.45};

export function createScene() {
  return buildPlantScene(CFG, makeTslPalette(PAL));
}

export default createScene;
