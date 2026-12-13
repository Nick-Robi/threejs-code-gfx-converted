import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "16_hydro_pelton_turbine_physical", "archetype": "turbine", "seed": 1480};
const PAL = {"matMode": "physical", "primary": "#466278", "secondary": "#262f38", "accent": "#b88a32", "glow": "#38bdf8", "primaryOpts": {"pattern": "scales", "seed": 256, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildMachineryScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
