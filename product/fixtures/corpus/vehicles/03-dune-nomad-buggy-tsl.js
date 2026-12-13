import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "03_dune_nomad_buggy_tsl", "archetype": "buggy", "seed": 401, "scale": 1.04};
const PAL = {"tslPrimary": "karstRock", "tslSecondary": "concrete", "tslAccent": "scales", "primary": "#b87936", "secondary": "#2c2824", "accent": "#9ca3af", "glow": "#fbbf24", "displaceAmp": 0.015, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildVehicleScene(CFG, makeTslPalette(PAL));
}

export default createScene;
