import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "19_nordic_raider_brig_lambert", "archetype": "ship", "seed": 495};
const PAL = {"matMode": "lambert", "primary": "#523828", "secondary": "#24272c", "accent": "#9e332c", "glow": "#fde68a", "primaryOpts": {"pattern": "bricks", "seed": 59, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildVehicleScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
