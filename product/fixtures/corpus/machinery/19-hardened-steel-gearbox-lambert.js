import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "19_hardened_steel_gearbox_lambert", "archetype": "gears", "seed": 1495};
const PAL = {"matMode": "lambert", "primary": "#64748b", "secondary": "#262c34", "accent": "#c2410c", "glow": "#fb923c", "primaryOpts": {"pattern": "stripes", "seed": 259, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildMachineryScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
