import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "17_scarlet_baron_biplane_textured", "archetype": "biplane", "seed": 485};
const PAL = {"matMode": "textured", "primary": "#a82424", "secondary": "#242428", "accent": "#d6c7a1", "glow": "#fed7aa", "primaryOpts": {"pattern": "scales", "seed": 57, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildVehicleScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
