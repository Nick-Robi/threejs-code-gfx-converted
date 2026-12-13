import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "04_sandstone_sun_sanctuary_tsl", "archetype": "temple", "seed": 1248, "scale": 1.1};
const PAL = {"tslPrimary": "foliage", "tslSecondary": "bark", "tslAccent": "wood", "primary": "#c79f6b", "secondary": "#7a5e3f", "accent": "#d49831", "glow": "#fde68a", "displaceAmp": 0.0, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildBuildingScene(CFG, makeTslPalette(PAL));
}

export default createScene;
