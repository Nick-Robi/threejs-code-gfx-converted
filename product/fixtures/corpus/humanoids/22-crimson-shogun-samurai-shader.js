import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "22_crimson_shogun_samurai_shader", "archetype": "samurai", "seed": 310};
const PAL = {"matMode": "shader", "primary": "#8f1d24", "secondary": "#1d1f24", "accent": "#d4a63a", "glow": "#facc15", "primaryOpts": {"pattern": "scales", "seed": 22, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildHumanoidScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
