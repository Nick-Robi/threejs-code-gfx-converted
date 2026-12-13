import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "13_iridescent_stag_beetle_tsl", "archetype": "insect", "seed": 1591, "scale": 0.92};
const PAL = {"tslPrimary": "karstRock", "tslSecondary": "concrete", "tslAccent": "scales", "primary": "#224a42", "secondary": "#162426", "accent": "#7a5228", "glow": "#34d399", "displaceAmp": 0.015, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildAnimalScene(CFG, makeTslPalette(PAL));
}

export default createScene;
