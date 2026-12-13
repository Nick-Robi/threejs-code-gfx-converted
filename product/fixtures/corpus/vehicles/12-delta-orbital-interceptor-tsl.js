import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "12_delta_orbital_interceptor_tsl", "archetype": "spacecraft", "seed": 464, "scale": 1.1};
const PAL = {"tslPrimary": "romanPaving", "tslSecondary": "bricks", "tslAccent": "wood", "primary": "#cbd5e1", "secondary": "#334155", "accent": "#0284c7", "glow": "#38bdf8", "displaceAmp": 0.0, "scale": 3.25, "iridescence": 0.45};

export function createScene() {
  return buildVehicleScene(CFG, makeTslPalette(PAL));
}

export default createScene;
