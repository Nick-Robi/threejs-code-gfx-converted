import { buildPlantScene } from "../lib/builders_plants.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "10_imperial_pink_lotus_tsl", "archetype": "flower", "seed": 730, "scale": 0.98};
const PAL = {"tslPrimary": "ice", "tslSecondary": "karstRock", "tslAccent": "crystal", "primary": "#d96690", "secondary": "#2f6b3a", "accent": "#f59e0b", "glow": "#fef08a", "displaceAmp": 0.016, "scale": 5.2, "iridescence": 0.0};

export function createScene() {
  return buildPlantScene(CFG, makeTslPalette(PAL));
}

export default createScene;
