import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "16_canary_stearman_biplane_physical", "archetype": "biplane", "seed": 480};
const PAL = {"matMode": "physical", "primary": "#e6b822", "secondary": "#2c241d", "accent": "#9e2525", "glow": "#fef08a", "primaryOpts": {"pattern": "stripes", "seed": 56, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildVehicleScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
