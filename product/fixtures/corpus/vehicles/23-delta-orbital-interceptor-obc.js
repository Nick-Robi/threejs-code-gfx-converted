import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "23_delta_orbital_interceptor_obc", "archetype": "spacecraft", "seed": 515};
const PAL = {"matMode": "obc", "primary": "#cbd5e1", "secondary": "#334155", "accent": "#0284c7", "glow": "#38bdf8", "primaryOpts": {"pattern": "bricks", "seed": 63, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildVehicleScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
