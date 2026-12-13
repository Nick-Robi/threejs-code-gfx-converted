import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "08_pacific_green_sea_turtle_tsl", "archetype": "turtle", "seed": 1556, "scale": 1.1};
const PAL = {"tslPrimary": "romanPaving", "tslSecondary": "bricks", "tslAccent": "wood", "primary": "#46633d", "secondary": "#5e6e4a", "accent": "#9c8d62", "glow": "#34d399", "displaceAmp": 0.0, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildAnimalScene(CFG, makeTslPalette(PAL));
}

export default createScene;
