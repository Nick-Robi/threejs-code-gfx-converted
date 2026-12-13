import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "25_urban_biped_strider_mech_physical", "archetype": "mech", "seed": 525};
const PAL = {"matMode": "physical", "primary": "#5c6852", "secondary": "#2b302a", "accent": "#d97706", "glow": "#facc15", "primaryOpts": {"pattern": "scales", "seed": 65, "vertexColors": false, "iridescence": 0.65}};

export function createScene() {
  return buildVehicleScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
