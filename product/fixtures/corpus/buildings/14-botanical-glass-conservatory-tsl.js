import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "14_botanical_glass_conservatory_tsl", "archetype": "dome", "seed": 1318, "scale": 0.98};
const PAL = {"tslPrimary": "karstRock", "tslSecondary": "concrete", "tslAccent": "scales", "primary": "#d4dcd8", "secondary": "#3b5246", "accent": "#8c6d3b", "glow": "#86efac", "displaceAmp": 0.015, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildBuildingScene(CFG, makeTslPalette(PAL));
}

export default createScene;
