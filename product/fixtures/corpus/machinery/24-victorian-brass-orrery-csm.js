import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "24_victorian_brass_orrery_csm", "archetype": "astrolabe", "seed": 1520};
const PAL = {"matMode": "csm", "primary": "#b8862e", "secondary": "#362b22", "accent": "#d9b04c", "glow": "#fde047", "primaryOpts": {"pattern": "scales", "seed": 264, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildMachineryScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
