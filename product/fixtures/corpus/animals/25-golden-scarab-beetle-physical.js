import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "25_golden_scarab_beetle_physical", "archetype": "insect", "seed": 1325};
const PAL = {"matMode": "physical", "primary": "#b88a28", "secondary": "#2d3830", "accent": "#d4af37", "glow": "#fde047", "primaryOpts": {"pattern": "scales", "seed": 225, "vertexColors": false, "iridescence": 0.65}};

export function createScene() {
  return buildAnimalScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
