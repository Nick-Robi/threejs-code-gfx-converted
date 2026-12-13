import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "05_canary_stearman_biplane_tsl", "archetype": "biplane", "seed": 415, "scale": 0.92};
const PAL = {"tslPrimary": "bricks", "tslSecondary": "romanPaving", "tslAccent": "patinaBronze", "primary": "#e6b822", "secondary": "#2c241d", "accent": "#9e2525", "glow": "#fef08a", "displaceAmp": 0.0, "scale": 5.2, "iridescence": 0.45};

export function createScene() {
  return buildVehicleScene(CFG, makeTslPalette(PAL));
}

export default createScene;
