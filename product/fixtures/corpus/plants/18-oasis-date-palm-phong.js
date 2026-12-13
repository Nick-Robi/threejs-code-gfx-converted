import { buildPlantScene } from "../lib/builders_plants.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "18_oasis_date_palm_phong", "archetype": "palm", "seed": 690};
const PAL = {"matMode": "phong", "primary": "#4c8738", "secondary": "#785f46", "accent": "#8c562b", "glow": "#bef264", "primaryOpts": {"pattern": "bricks", "seed": 98, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildPlantScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
