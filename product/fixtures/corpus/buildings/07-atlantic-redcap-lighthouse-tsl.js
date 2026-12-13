import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "07_atlantic_redcap_lighthouse_tsl", "archetype": "lighthouse", "seed": 1269, "scale": 1.04};
const PAL = {"tslPrimary": "patinaBronze", "tslSecondary": "marble", "tslAccent": "rust", "primary": "#eaecef", "secondary": "#646a72", "accent": "#c42b2b", "glow": "#fef08a", "displaceAmp": 0.0, "scale": 3.25, "iridescence": 0.0};

export function createScene() {
  return buildBuildingScene(CFG, makeTslPalette(PAL));
}

export default createScene;
