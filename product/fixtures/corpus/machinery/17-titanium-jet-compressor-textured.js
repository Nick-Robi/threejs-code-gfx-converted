import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "17_titanium_jet_compressor_textured", "archetype": "turbine", "seed": 1485};
const PAL = {"matMode": "textured", "primary": "#8a96a3", "secondary": "#2b313a", "accent": "#d97706", "glow": "#fb923c", "primaryOpts": {"pattern": "panels", "seed": 257, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildMachineryScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
