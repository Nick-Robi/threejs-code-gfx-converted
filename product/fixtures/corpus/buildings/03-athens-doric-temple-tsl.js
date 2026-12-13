import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "03_athens_doric_temple_tsl", "archetype": "temple", "seed": 1241, "scale": 1.04};
const PAL = {"tslPrimary": "crystal", "tslSecondary": "concrete", "tslAccent": "lava", "primary": "#dfd6c7", "secondary": "#a89d8a", "accent": "#c9b99b", "glow": "#fef3c7", "displaceAmp": 0.018, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildBuildingScene(CFG, makeTslPalette(PAL));
}

export default createScene;
