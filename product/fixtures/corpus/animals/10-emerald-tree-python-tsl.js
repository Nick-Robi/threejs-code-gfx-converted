import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "10_emerald_tree_python_tsl", "archetype": "serpent", "seed": 1570, "scale": 0.98};
const PAL = {"tslPrimary": "rust", "tslSecondary": "concrete", "tslAccent": "patinaBronze", "primary": "#2e783d", "secondary": "#1d4a28", "accent": "#d4b83b", "glow": "#a3e635", "displaceAmp": 0.0, "scale": 5.2, "iridescence": 0.0};

export function createScene() {
  return buildAnimalScene(CFG, makeTslPalette(PAL));
}

export default createScene;
