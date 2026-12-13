import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "05_apollo_eva_explorer_tsl", "archetype": "astronaut", "seed": 135, "scale": 0.92};
const PAL = {"tslPrimary": "scales", "tslSecondary": "roughClay", "tslAccent": "crystal", "primary": "#e6e9ed", "secondary": "#525c68", "accent": "#d49c2f", "glow": "#60a5fa", "displaceAmp": 0.0, "scale": 5.2, "iridescence": 0.45};

export function createScene() {
  return buildHumanoidScene(CFG, makeTslPalette(PAL));
}

export default createScene;
