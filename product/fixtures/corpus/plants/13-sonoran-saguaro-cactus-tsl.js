import { buildPlantScene } from "../lib/builders_plants.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "13_sonoran_saguaro_cactus_tsl", "archetype": "succulent", "seed": 751, "scale": 0.92};
const PAL = {"tslPrimary": "rust", "tslSecondary": "concrete", "tslAccent": "patinaBronze", "primary": "#3e7845", "secondary": "#52463a", "accent": "#b85d38", "glow": "#86efac", "displaceAmp": 0.0, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildPlantScene(CFG, makeTslPalette(PAL));
}

export default createScene;
