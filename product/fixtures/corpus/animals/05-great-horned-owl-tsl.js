import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "05_great_horned_owl_tsl", "archetype": "bird", "seed": 1535, "scale": 0.92};
const PAL = {"tslPrimary": "lava", "tslSecondary": "concrete", "tslAccent": "crystal", "primary": "#6e553e", "secondary": "#3d2f24", "accent": "#c79a42", "glow": "#f59e0b", "displaceAmp": 0.014, "scale": 5.2, "iridescence": 0.45};

export function createScene() {
  return buildAnimalScene(CFG, makeTslPalette(PAL));
}

export default createScene;
