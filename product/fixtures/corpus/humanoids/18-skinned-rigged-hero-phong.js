import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "18_skinned_rigged_hero_phong", "archetype": "skinned", "seed": 290, "morph": false};
const PAL = {"matMode": "phong", "primary": "#4d6b8a", "secondary": "#2c3645", "accent": "#d97706", "glow": "#34d399", "primaryOpts": {"pattern": "scales", "seed": 18, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildHumanoidScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
