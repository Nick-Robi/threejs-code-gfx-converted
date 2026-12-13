import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "03_royal_highland_stag_tsl", "archetype": "quadruped", "seed": 1521, "scale": 1.04, "skinnedTail": true};
const PAL = {"tslPrimary": "foliage", "tslSecondary": "bark", "tslAccent": "wood", "primary": "#7a583b", "secondary": "#453224", "accent": "#c7b89e", "glow": "#fde68a", "displaceAmp": 0.0, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildAnimalScene(CFG, makeTslPalette(PAL));
}

export default createScene;
