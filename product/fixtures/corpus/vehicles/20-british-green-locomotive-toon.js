import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "20_british_green_locomotive_toon", "archetype": "locomotive", "seed": 500};
const PAL = {"matMode": "toon", "primary": "#1f5438", "secondary": "#1c1f24", "accent": "#c92b24", "glow": "#fde047", "primaryOpts": {"pattern": "stripes", "seed": 60, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildVehicleScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
