import { buildPlantScene } from "../lib/builders_plants.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "01_gnarled_meadow_oak_tsl", "archetype": "tree", "seed": 667, "scale": 0.92, "useColors": true};
const PAL = {"tslPrimary": "wood", "tslSecondary": "bark", "tslAccent": "rust", "primary": "#3a6e32", "secondary": "#4d3826", "accent": "#7cb342", "glow": "#bef264", "displaceAmp": 0.0, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildPlantScene(CFG, makeTslPalette(PAL));
}

export default createScene;
