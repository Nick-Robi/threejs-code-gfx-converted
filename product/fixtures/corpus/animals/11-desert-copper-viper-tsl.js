import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "11_desert_copper_viper_tsl", "archetype": "serpent", "seed": 1577, "scale": 1.04};
const PAL = {"tslPrimary": "marble", "tslSecondary": "bricks", "tslAccent": "patinaBronze", "primary": "#9e5c34", "secondary": "#5c341f", "accent": "#d4a66a", "glow": "#fb923c", "displaceAmp": 0.0, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildAnimalScene(CFG, makeTslPalette(PAL));
}

export default createScene;
