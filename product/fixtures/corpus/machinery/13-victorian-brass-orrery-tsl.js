import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "13_victorian_brass_orrery_tsl", "archetype": "astrolabe", "seed": 1871, "scale": 0.92};
const PAL = {"tslPrimary": "scales", "tslSecondary": "roughClay", "tslAccent": "crystal", "primary": "#b8862e", "secondary": "#362b22", "accent": "#d9b04c", "glow": "#fde047", "displaceAmp": 0.0, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildMachineryScene(CFG, makeTslPalette(PAL));
}

export default createScene;
