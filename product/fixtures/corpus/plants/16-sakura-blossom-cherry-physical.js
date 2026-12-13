import { buildPlantScene } from "../lib/builders_plants.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "16_sakura_blossom_cherry_physical", "archetype": "tree", "seed": 680};
const PAL = {"matMode": "physical", "primary": "#e69cb5", "secondary": "#4f372d", "accent": "#f472b6", "glow": "#fbcfe8", "primaryOpts": {"pattern": "scales", "seed": 96, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildPlantScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
