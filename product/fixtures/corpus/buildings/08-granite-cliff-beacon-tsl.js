import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "08_granite_cliff_beacon_tsl", "archetype": "lighthouse", "seed": 1276, "scale": 1.1};
const PAL = {"tslPrimary": "ice", "tslSecondary": "karstRock", "tslAccent": "crystal", "primary": "#9e988c", "secondary": "#524f49", "accent": "#1d4ed8", "glow": "#fde047", "displaceAmp": 0.016, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildBuildingScene(CFG, makeTslPalette(PAL));
}

export default createScene;
