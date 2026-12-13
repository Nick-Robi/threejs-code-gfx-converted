import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "12_solaris_amber_pylon_tsl", "archetype": "crystal", "seed": 2144, "scale": 1.1};
const PAL = {"tslPrimary": "scales", "tslSecondary": "roughClay", "tslAccent": "crystal", "primary": "#b45309", "secondary": "#2b2926", "accent": "#f59e0b", "glow": "#fde047", "displaceAmp": 0.0, "scale": 3.25, "iridescence": 0.45};

export function createScene() {
  return buildFantasyScene(CFG, makeTslPalette(PAL));
}

export default createScene;
