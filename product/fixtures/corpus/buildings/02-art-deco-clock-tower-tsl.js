import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "02_art_deco_clock_tower_tsl", "archetype": "tower", "seed": 1234, "scale": 0.98};
const PAL = {"tslPrimary": "bricks", "tslSecondary": "romanPaving", "tslAccent": "patinaBronze", "primary": "#c9bda8", "secondary": "#575046", "accent": "#b88a34", "glow": "#fde047", "displaceAmp": 0.0, "scale": 3.25, "iridescence": 0.0};

export function createScene() {
  return buildBuildingScene(CFG, makeTslPalette(PAL));
}

export default createScene;
