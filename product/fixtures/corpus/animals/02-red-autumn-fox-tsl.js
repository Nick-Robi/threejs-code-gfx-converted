import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "02_red_autumn_fox_tsl", "archetype": "quadruped", "seed": 1514, "scale": 0.98};
const PAL = {"tslPrimary": "crystal", "tslSecondary": "concrete", "tslAccent": "lava", "primary": "#bd5224", "secondary": "#2b2421", "accent": "#ede6dd", "glow": "#fbbf24", "displaceAmp": 0.018, "scale": 3.25, "iridescence": 0.0};

export function createScene() {
  return buildAnimalScene(CFG, makeTslPalette(PAL));
}

export default createScene;
