import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "08_nordic_raider_brig_tsl", "archetype": "ship", "seed": 436, "scale": 1.1};
const PAL = {"tslPrimary": "sand", "tslSecondary": "karstRock", "tslAccent": "roughClay", "primary": "#523828", "secondary": "#24272c", "accent": "#9e332c", "glow": "#fde68a", "displaceAmp": 0.0, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildVehicleScene(CFG, makeTslPalette(PAL));
}

export default createScene;
