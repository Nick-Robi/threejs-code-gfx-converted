import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "19_skinned_morph_acrobat_lambert", "archetype": "skinned", "seed": 295, "morph": false};
const PAL = {"matMode": "lambert", "primary": "#7c4d6b", "secondary": "#2f2736", "accent": "#f59e0b", "glow": "#a78bfa", "primaryOpts": {"pattern": "panels", "seed": 19, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildHumanoidScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
