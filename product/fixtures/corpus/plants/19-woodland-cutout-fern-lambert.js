import { buildPlantScene } from "../lib/builders_plants.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "19_woodland_cutout_fern_lambert", "archetype": "fern", "seed": 695, "alphaCutout": true};
const PAL = {"matMode": "lambert", "primary": "#2f6e33", "secondary": "#403126", "accent": "#65a30d", "glow": "#bef264", "primaryOpts": {"pattern": "stripes", "seed": 99, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildPlantScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
