import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "07_skinned_rigged_hero_tsl", "archetype": "skinned", "seed": 149, "scale": 1.04, "morph": true};
const PAL = {"tslPrimary": "crystal", "tslSecondary": "concrete", "tslAccent": "lava", "primary": "#4d6b8a", "secondary": "#2c3645", "accent": "#d97706", "glow": "#34d399", "displaceAmp": 0.018, "scale": 3.25, "iridescence": 0.0};

export function createScene() {
  return buildHumanoidScene(CFG, makeTslPalette(PAL));
}

export default createScene;
