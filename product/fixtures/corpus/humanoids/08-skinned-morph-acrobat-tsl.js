import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "08_skinned_morph_acrobat_tsl", "archetype": "skinned", "seed": 156, "scale": 1.1, "morph": true};
const PAL = {"tslPrimary": "foliage", "tslSecondary": "bark", "tslAccent": "wood", "primary": "#7c4d6b", "secondary": "#2f2736", "accent": "#f59e0b", "glow": "#a78bfa", "displaceAmp": 0.0, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildHumanoidScene(CFG, makeTslPalette(PAL));
}

export default createScene;
