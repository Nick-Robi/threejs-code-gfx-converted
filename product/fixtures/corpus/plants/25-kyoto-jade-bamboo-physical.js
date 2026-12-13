import { buildPlantScene } from "../lib/builders_plants.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "25_kyoto_jade_bamboo_physical", "archetype": "bamboo", "seed": 725};
const PAL = {"matMode": "physical", "primary": "#558c3e", "secondary": "#386329", "accent": "#a3b856", "glow": "#d9f99d", "primaryOpts": {"pattern": "panels", "seed": 105, "vertexColors": false, "iridescence": 0.65}};

export function createScene() {
  return buildPlantScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
