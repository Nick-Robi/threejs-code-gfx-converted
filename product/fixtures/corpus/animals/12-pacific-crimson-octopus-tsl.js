import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "12_pacific_crimson_octopus_tsl", "archetype": "octopus", "seed": 1584, "scale": 1.1};
const PAL = {"tslPrimary": "wood", "tslSecondary": "bark", "tslAccent": "rust", "primary": "#a83834", "secondary": "#6e2524", "accent": "#d97a54", "glow": "#fb7185", "displaceAmp": 0.0, "scale": 3.25, "iridescence": 0.45};

export function createScene() {
  return buildAnimalScene(CFG, makeTslPalette(PAL));
}

export default createScene;
