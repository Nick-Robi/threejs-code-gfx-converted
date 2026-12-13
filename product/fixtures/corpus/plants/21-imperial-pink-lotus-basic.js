import { buildPlantScene } from "../lib/builders_plants.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "21_imperial_pink_lotus_basic", "archetype": "flower", "seed": 705};
const PAL = {"matMode": "basic", "primary": "#d96690", "secondary": "#2f6b3a", "accent": "#f59e0b", "glow": "#fef08a", "primaryOpts": {"pattern": "panels", "seed": 101, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildPlantScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
