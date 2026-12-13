import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "03_redrock_canyon_cliff_tsl", "archetype": "cliff", "seed": 961, "scale": 1.04};
const PAL = {"tslPrimary": "bricks", "tslSecondary": "romanPaving", "tslAccent": "patinaBronze", "primary": "#a64f33", "secondary": "#6b3324", "accent": "#d18456", "glow": "#fed7aa", "displaceAmp": 0.0, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildEnvironmentScene(CFG, makeTslPalette(PAL));
}

export default createScene;
