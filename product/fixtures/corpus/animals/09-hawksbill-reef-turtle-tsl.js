import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "09_hawksbill_reef_turtle_tsl", "archetype": "turtle", "seed": 1563, "scale": 0.92};
const PAL = {"tslPrimary": "runic", "tslSecondary": "concrete", "tslAccent": "patinaBronze", "primary": "#7a512d", "secondary": "#4a3e2e", "accent": "#c99646", "glow": "#2dd4bf", "displaceAmp": 0.0, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildAnimalScene(CFG, makeTslPalette(PAL));
}

export default createScene;
