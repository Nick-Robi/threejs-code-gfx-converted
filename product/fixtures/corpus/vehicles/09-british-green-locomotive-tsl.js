import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "09_british_green_locomotive_tsl", "archetype": "locomotive", "seed": 443, "scale": 0.92};
const PAL = {"tslPrimary": "lava", "tslSecondary": "concrete", "tslAccent": "crystal", "primary": "#1f5438", "secondary": "#1c1f24", "accent": "#c92b24", "glow": "#fde047", "displaceAmp": 0.014, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildVehicleScene(CFG, makeTslPalette(PAL));
}

export default createScene;
