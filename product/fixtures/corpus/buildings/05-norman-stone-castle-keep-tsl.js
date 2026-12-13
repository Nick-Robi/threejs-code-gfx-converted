import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "05_norman_stone_castle_keep_tsl", "archetype": "castle", "seed": 1255, "scale": 0.92};
const PAL = {"tslPrimary": "sand", "tslSecondary": "karstRock", "tslAccent": "roughClay", "primary": "#7a7c7d", "secondary": "#4c4f52", "accent": "#354a6b", "glow": "#fbbf24", "displaceAmp": 0.0, "scale": 5.2, "iridescence": 0.45};

export function createScene() {
  return buildBuildingScene(CFG, makeTslPalette(PAL));
}

export default createScene;
