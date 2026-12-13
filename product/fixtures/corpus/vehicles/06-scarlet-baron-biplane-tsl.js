import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "06_scarlet_baron_biplane_tsl", "archetype": "biplane", "seed": 422, "scale": 0.98};
const PAL = {"tslPrimary": "crystal", "tslSecondary": "concrete", "tslAccent": "lava", "primary": "#a82424", "secondary": "#242428", "accent": "#d6c7a1", "glow": "#fed7aa", "displaceAmp": 0.018, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildVehicleScene(CFG, makeTslPalette(PAL));
}

export default createScene;
