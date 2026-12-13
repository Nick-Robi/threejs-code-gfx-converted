import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "05_mediterranean_sandy_cove_tsl", "archetype": "beach", "seed": 975, "scale": 0.92};
const PAL = {"tslPrimary": "foliage", "tslSecondary": "bark", "tslAccent": "wood", "primary": "#d6be8f", "secondary": "#7a6852", "accent": "#c49a6c", "glow": "#7dd3fc", "displaceAmp": 0.0, "scale": 5.2, "iridescence": 0.45};

export function createScene() {
  return buildEnvironmentScene(CFG, makeTslPalette(PAL));
}

export default createScene;
