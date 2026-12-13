import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "01_factory_orange_robot_arm_tsl", "archetype": "robotarm", "seed": 1787, "scale": 0.92};
const PAL = {"tslPrimary": "crystal", "tslSecondary": "concrete", "tslAccent": "lava", "primary": "#d96b1f", "secondary": "#2b3038", "accent": "#94a3b8", "glow": "#38bdf8", "displaceAmp": 0.018, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildMachineryScene(CFG, makeTslPalette(PAL));
}

export default createScene;
