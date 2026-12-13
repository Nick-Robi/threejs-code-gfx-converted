import { buildPlantScene } from "../lib/builders_plants.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "11_golden_sunflower_bloom_tsl", "archetype": "flower", "seed": 737, "scale": 1.04};
const PAL = {"tslPrimary": "romanPaving", "tslSecondary": "bricks", "tslAccent": "wood", "primary": "#eab308", "secondary": "#2d6435", "accent": "#4a2e1b", "glow": "#fde047", "displaceAmp": 0.0, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildPlantScene(CFG, makeTslPalette(PAL));
}

export default createScene;
