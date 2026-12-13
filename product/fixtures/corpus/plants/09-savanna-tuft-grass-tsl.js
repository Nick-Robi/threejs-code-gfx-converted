import { buildPlantScene } from "../lib/builders_plants.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "09_savanna_tuft_grass_tsl", "archetype": "grass", "seed": 723, "scale": 0.92};
const PAL = {"tslPrimary": "patinaBronze", "tslSecondary": "marble", "tslAccent": "rust", "primary": "#85993b", "secondary": "#4f4030", "accent": "#ca8a04", "glow": "#fef08a", "displaceAmp": 0.0, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildPlantScene(CFG, makeTslPalette(PAL));
}

export default createScene;
