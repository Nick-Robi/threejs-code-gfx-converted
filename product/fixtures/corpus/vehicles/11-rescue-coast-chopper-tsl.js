import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "11_rescue_coast_chopper_tsl", "archetype": "helicopter", "seed": 457, "scale": 1.04};
const PAL = {"tslPrimary": "ice", "tslSecondary": "karstRock", "tslAccent": "crystal", "primary": "#d94f26", "secondary": "#27303c", "accent": "#e2e8f0", "glow": "#38bdf8", "displaceAmp": 0.016, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildVehicleScene(CFG, makeTslPalette(PAL));
}

export default createScene;
