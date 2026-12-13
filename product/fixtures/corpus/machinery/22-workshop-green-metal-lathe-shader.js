import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "22_workshop_green_metal_lathe_shader", "archetype": "lathe", "seed": 1510};
const PAL = {"matMode": "shader", "primary": "#2e634b", "secondary": "#262c30", "accent": "#b8c0c8", "glow": "#86efac", "primaryOpts": {"pattern": "bricks", "seed": 262, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildMachineryScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
