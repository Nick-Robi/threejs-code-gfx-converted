import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "24_corsair_deep_starfighter_csm", "archetype": "spacecraft", "seed": 520};
const PAL = {"matMode": "csm", "primary": "#475569", "secondary": "#1e293b", "accent": "#ea580c", "glow": "#fb923c", "primaryOpts": {"pattern": "stripes", "seed": 64, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildVehicleScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
