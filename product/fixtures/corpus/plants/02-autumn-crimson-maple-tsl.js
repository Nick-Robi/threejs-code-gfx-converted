import { buildPlantScene } from "../lib/builders_plants.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "02_autumn_crimson_maple_tsl", "archetype": "tree", "seed": 674, "scale": 0.98, "useColors": true};
const PAL = {"tslPrimary": "karstRock", "tslSecondary": "concrete", "tslAccent": "scales", "primary": "#b84325", "secondary": "#4a3328", "accent": "#d97706", "glow": "#fde047", "displaceAmp": 0.015, "scale": 3.25, "iridescence": 0.0};

export function createScene() {
  return buildPlantScene(CFG, makeTslPalette(PAL));
}

export default createScene;
