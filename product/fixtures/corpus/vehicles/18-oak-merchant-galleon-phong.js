import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "18_oak_merchant_galleon_phong", "archetype": "ship", "seed": 490};
const PAL = {"matMode": "phong", "primary": "#6b4426", "secondary": "#38261a", "accent": "#d8ccb2", "glow": "#fbbf24", "primaryOpts": {"pattern": "panels", "seed": 58, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildVehicleScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
