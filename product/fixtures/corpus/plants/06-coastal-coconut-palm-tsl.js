import { buildPlantScene } from "../lib/builders_plants.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "06_coastal_coconut_palm_tsl", "archetype": "palm", "seed": 702, "scale": 0.98};
const PAL = {"tslPrimary": "foliage", "tslSecondary": "bark", "tslAccent": "wood", "primary": "#387836", "secondary": "#6e5641", "accent": "#5c3d24", "glow": "#a3e635", "displaceAmp": 0.0, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildPlantScene(CFG, makeTslPalette(PAL));
}

export default createScene;
