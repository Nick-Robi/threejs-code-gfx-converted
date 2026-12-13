import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "01_timber_gray_wolf_tsl", "archetype": "quadruped", "seed": 1507, "scale": 0.92, "skinnedTail": true};
const PAL = {"tslPrimary": "bricks", "tslSecondary": "romanPaving", "tslAccent": "patinaBronze", "primary": "#696e75", "secondary": "#3c4047", "accent": "#949aa3", "glow": "#fde047", "displaceAmp": 0.0, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildAnimalScene(CFG, makeTslPalette(PAL));
}

export default createScene;
