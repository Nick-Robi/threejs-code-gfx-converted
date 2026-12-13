import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "14_urban_biped_strider_mech_tsl", "archetype": "mech", "seed": 478, "scale": 0.98};
const PAL = {"tslPrimary": "rust", "tslSecondary": "concrete", "tslAccent": "patinaBronze", "primary": "#5c6852", "secondary": "#2b302a", "accent": "#d97706", "glow": "#facc15", "displaceAmp": 0.0, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildVehicleScene(CFG, makeTslPalette(PAL));
}

export default createScene;
