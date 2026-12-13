import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "02_templar_crusader_cape_tsl", "archetype": "knight", "seed": 114, "scale": 0.98};
const PAL = {"tslPrimary": "marble", "tslSecondary": "bricks", "tslAccent": "patinaBronze", "primary": "#b4bcc6", "secondary": "#3d2e26", "accent": "#b82828", "glow": "#fbbf24", "displaceAmp": 0.0, "scale": 3.25, "iridescence": 0.0};

export function createScene() {
  return buildHumanoidScene(CFG, makeTslPalette(PAL));
}

export default createScene;
