import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "09_utah_sandstone_arch_tsl", "archetype": "arch", "seed": 1003, "scale": 0.92};
const PAL = {"tslPrimary": "ice", "tslSecondary": "karstRock", "tslAccent": "crystal", "primary": "#b86239", "secondary": "#783f25", "accent": "#d98b5b", "glow": "#fed7aa", "displaceAmp": 0.016, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildEnvironmentScene(CFG, makeTslPalette(PAL));
}

export default createScene;
