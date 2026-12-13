import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "07_oak_merchant_galleon_tsl", "archetype": "ship", "seed": 429, "scale": 1.04};
const PAL = {"tslPrimary": "foliage", "tslSecondary": "bark", "tslAccent": "wood", "primary": "#6b4426", "secondary": "#38261a", "accent": "#d8ccb2", "glow": "#fbbf24", "displaceAmp": 0.0, "scale": 3.25, "iridescence": 0.0};

export function createScene() {
  return buildVehicleScene(CFG, makeTslPalette(PAL));
}

export default createScene;
