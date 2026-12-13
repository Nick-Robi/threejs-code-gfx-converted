import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "15_arctic_recon_rover_standard", "archetype": "buggy", "seed": 475};
const PAL = {"matMode": "standard", "primary": "#d4dde6", "secondary": "#313b46", "accent": "#dc2626", "glow": "#38bdf8", "primaryOpts": {"pattern": "bricks", "seed": 55, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildVehicleScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
