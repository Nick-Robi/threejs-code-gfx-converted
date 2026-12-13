import { buildPlantScene } from "../lib/builders_plants.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "22_golden_sunflower_bloom_shader", "archetype": "flower", "seed": 710};
const PAL = {"matMode": "shader", "primary": "#eab308", "secondary": "#2d6435", "accent": "#4a2e1b", "glow": "#fde047", "primaryOpts": {"pattern": "bricks", "seed": 102, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildPlantScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
