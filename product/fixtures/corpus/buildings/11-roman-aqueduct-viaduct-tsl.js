import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "11_roman_aqueduct_viaduct_tsl", "archetype": "bridge", "seed": 1297, "scale": 1.04};
const PAL = {"tslPrimary": "rust", "tslSecondary": "concrete", "tslAccent": "patinaBronze", "primary": "#b8ac98", "secondary": "#786f61", "accent": "#8c7f6b", "glow": "#fef3c7", "displaceAmp": 0.0, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildBuildingScene(CFG, makeTslPalette(PAL));
}

export default createScene;
