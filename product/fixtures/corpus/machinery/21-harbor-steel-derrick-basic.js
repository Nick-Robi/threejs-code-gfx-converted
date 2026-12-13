import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "21_harbor_steel_derrick_basic", "archetype": "crane", "seed": 1505};
const PAL = {"matMode": "basic", "primary": "#2e5a88", "secondary": "#242a33", "accent": "#e58c1f", "glow": "#38bdf8", "primaryOpts": {"pattern": "panels", "seed": 261, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildMachineryScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
