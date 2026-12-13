import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "21_emerald_tree_python_basic", "archetype": "serpent", "seed": 1305};
const PAL = {"matMode": "basic", "primary": "#2e783d", "secondary": "#1d4a28", "accent": "#d4b83b", "glow": "#a3e635", "primaryOpts": {"pattern": "scales", "seed": 221, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildAnimalScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
