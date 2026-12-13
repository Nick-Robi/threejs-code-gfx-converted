import { buildPlantScene } from "../lib/builders_plants.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "12_crimson_staghorn_coral_tsl", "archetype": "coral", "seed": 744, "scale": 1.1};
const PAL = {"tslPrimary": "runic", "tslSecondary": "concrete", "tslAccent": "patinaBronze", "primary": "#cc4b57", "secondary": "#3f464d", "accent": "#f97316", "glow": "#22d3ee", "displaceAmp": 0.0, "scale": 3.25, "iridescence": 0.45};

export function createScene() {
  return buildPlantScene(CFG, makeTslPalette(PAL));
}

export default createScene;
