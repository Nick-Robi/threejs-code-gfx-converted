import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "24_iridescent_stag_beetle_csm", "archetype": "insect", "seed": 1320};
const PAL = {"matMode": "csm", "primary": "#224a42", "secondary": "#162426", "accent": "#7a5228", "glow": "#34d399", "primaryOpts": {"pattern": "stripes", "seed": 224, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildAnimalScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
