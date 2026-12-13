import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "07_golden_cliff_eagle_tsl", "archetype": "bird", "seed": 1549, "scale": 1.04};
const PAL = {"tslPrimary": "ice", "tslSecondary": "karstRock", "tslAccent": "crystal", "primary": "#593e28", "secondary": "#2e2016", "accent": "#d49b2a", "glow": "#facc15", "displaceAmp": 0.016, "scale": 3.25, "iridescence": 0.0};

export function createScene() {
  return buildAnimalScene(CFG, makeTslPalette(PAL));
}

export default createScene;
