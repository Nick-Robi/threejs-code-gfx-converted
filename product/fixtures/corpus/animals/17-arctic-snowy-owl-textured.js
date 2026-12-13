import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "17_arctic_snowy_owl_textured", "archetype": "bird", "seed": 1285};
const PAL = {"matMode": "textured", "primary": "#e6e9ec", "secondary": "#7c848c", "accent": "#d9a036", "glow": "#fde047", "primaryOpts": {"pattern": "scales", "seed": 217, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildAnimalScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
