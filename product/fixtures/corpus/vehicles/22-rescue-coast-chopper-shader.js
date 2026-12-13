import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "22_rescue_coast_chopper_shader", "archetype": "helicopter", "seed": 510};
const PAL = {"matMode": "shader", "primary": "#d94f26", "secondary": "#27303c", "accent": "#e2e8f0", "glow": "#38bdf8", "primaryOpts": {"pattern": "panels", "seed": 62, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildVehicleScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
