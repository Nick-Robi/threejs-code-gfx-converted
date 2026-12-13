import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "10_harbor_steel_derrick_tsl", "archetype": "crane", "seed": 1850, "scale": 0.98};
const PAL = {"tslPrimary": "marble", "tslSecondary": "bricks", "tslAccent": "patinaBronze", "primary": "#2e5a88", "secondary": "#242a33", "accent": "#e58c1f", "glow": "#38bdf8", "displaceAmp": 0.0, "scale": 5.2, "iridescence": 0.0};

export function createScene() {
  return buildMachineryScene(CFG, makeTslPalette(PAL));
}

export default createScene;
