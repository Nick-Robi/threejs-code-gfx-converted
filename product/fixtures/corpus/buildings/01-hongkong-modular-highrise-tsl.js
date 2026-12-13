import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "01_hongkong_modular_highrise_tsl", "archetype": "tower", "seed": 1227, "scale": 0.92};
const PAL = {"tslPrimary": "scales", "tslSecondary": "roughClay", "tslAccent": "crystal", "primary": "#94a0ad", "secondary": "#47525e", "accent": "#d97706", "glow": "#38bdf8", "displaceAmp": 0.0, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildBuildingScene(CFG, makeTslPalette(PAL));
}

export default createScene;
