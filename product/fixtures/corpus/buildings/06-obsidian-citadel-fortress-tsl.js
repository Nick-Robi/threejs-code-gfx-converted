import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "06_obsidian_citadel_fortress_tsl", "archetype": "castle", "seed": 1262, "scale": 0.98};
const PAL = {"tslPrimary": "lava", "tslSecondary": "concrete", "tslAccent": "crystal", "primary": "#3a3e47", "secondary": "#22252b", "accent": "#7c2d12", "glow": "#f97316", "displaceAmp": 0.014, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildBuildingScene(CFG, makeTslPalette(PAL));
}

export default createScene;
