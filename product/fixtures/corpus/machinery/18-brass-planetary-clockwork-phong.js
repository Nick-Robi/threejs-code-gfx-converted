import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "18_brass_planetary_clockwork_phong", "archetype": "gears", "seed": 1490};
const PAL = {"matMode": "phong", "primary": "#b88a32", "secondary": "#38342e", "accent": "#d4aa4c", "glow": "#fde047", "primaryOpts": {"pattern": "bricks", "seed": 258, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildMachineryScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
