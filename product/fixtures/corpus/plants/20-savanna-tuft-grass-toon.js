import { buildPlantScene } from "../lib/builders_plants.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "20_savanna_tuft_grass_toon", "archetype": "grass", "seed": 700};
const PAL = {"matMode": "toon", "primary": "#85993b", "secondary": "#4f4030", "accent": "#ca8a04", "glow": "#fef08a", "primaryOpts": {"pattern": "scales", "seed": 100, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildPlantScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
