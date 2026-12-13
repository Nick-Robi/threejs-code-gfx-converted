import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "04_dover_chalk_headland_tsl", "archetype": "cliff", "seed": 968, "scale": 1.1};
const PAL = {"tslPrimary": "crystal", "tslSecondary": "concrete", "tslAccent": "lava", "primary": "#d4d0c5", "secondary": "#8a8579", "accent": "#5c7a49", "glow": "#f5f5f4", "displaceAmp": 0.018, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildEnvironmentScene(CFG, makeTslPalette(PAL));
}

export default createScene;
