import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "04_chrome_blower_race_v8_tsl", "archetype": "engine", "seed": 1808, "scale": 1.1};
const PAL = {"tslPrimary": "lava", "tslSecondary": "concrete", "tslAccent": "crystal", "primary": "#94a3b8", "secondary": "#242930", "accent": "#c92b2b", "glow": "#f97316", "displaceAmp": 0.014, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildMachineryScene(CFG, makeTslPalette(PAL));
}

export default createScene;
