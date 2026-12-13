import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "04_arctic_recon_rover_tsl", "archetype": "buggy", "seed": 408, "scale": 1.1};
const PAL = {"tslPrimary": "scales", "tslSecondary": "roughClay", "tslAccent": "crystal", "primary": "#d4dde6", "secondary": "#313b46", "accent": "#dc2626", "glow": "#38bdf8", "displaceAmp": 0.0, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildVehicleScene(CFG, makeTslPalette(PAL));
}

export default createScene;
