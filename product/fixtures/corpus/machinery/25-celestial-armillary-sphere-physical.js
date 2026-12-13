import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "25_celestial_armillary_sphere_physical", "archetype": "astrolabe", "seed": 1525};
const PAL = {"matMode": "physical", "primary": "#9c7538", "secondary": "#29323c", "accent": "#60a5fa", "glow": "#7dd3fc", "primaryOpts": {"pattern": "panels", "seed": 265, "vertexColors": false, "iridescence": 0.65}};

export function createScene() {
  return buildMachineryScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
