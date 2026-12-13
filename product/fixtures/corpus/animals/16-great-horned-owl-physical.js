import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "16_great_horned_owl_physical", "archetype": "bird", "seed": 1280};
const PAL = {"matMode": "physical", "primary": "#6e553e", "secondary": "#3d2f24", "accent": "#c79a42", "glow": "#f59e0b", "primaryOpts": {"pattern": "stripes", "seed": 216, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildAnimalScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
