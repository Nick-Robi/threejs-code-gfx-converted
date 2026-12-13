import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "14_brass_clockwork_golem_tsl", "archetype": "robot", "seed": 198, "scale": 0.98};
const PAL = {"tslPrimary": "runic", "tslSecondary": "concrete", "tslAccent": "patinaBronze", "primary": "#8f6a34", "secondary": "#362b22", "accent": "#d99d3b", "glow": "#fb923c", "displaceAmp": 0.0, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildHumanoidScene(CFG, makeTslPalette(PAL));
}

export default createScene;
