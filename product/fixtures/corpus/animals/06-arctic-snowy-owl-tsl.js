import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "06_arctic_snowy_owl_tsl", "archetype": "bird", "seed": 1542, "scale": 0.98};
const PAL = {"tslPrimary": "patinaBronze", "tslSecondary": "marble", "tslAccent": "rust", "primary": "#e6e9ec", "secondary": "#7c848c", "accent": "#d9a036", "glow": "#fde047", "displaceAmp": 0.0, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildAnimalScene(CFG, makeTslPalette(PAL));
}

export default createScene;
