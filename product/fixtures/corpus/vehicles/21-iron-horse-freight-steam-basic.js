import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "21_iron_horse_freight_steam_basic", "archetype": "locomotive", "seed": 505};
const PAL = {"matMode": "basic", "primary": "#2c3138", "secondary": "#1a1c20", "accent": "#b8822e", "glow": "#fb923c", "primaryOpts": {"pattern": "scales", "seed": 61, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildVehicleScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
