import { buildPlantScene } from "../lib/builders_plants.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "08_woodland_cutout_fern_tsl", "archetype": "fern", "seed": 716, "scale": 1.1};
const PAL = {"tslPrimary": "lava", "tslSecondary": "concrete", "tslAccent": "crystal", "primary": "#2f6e33", "secondary": "#403126", "accent": "#65a30d", "glow": "#bef264", "displaceAmp": 0.014, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildPlantScene(CFG, makeTslPalette(PAL));
}

export default createScene;
