import { buildPlantScene } from "../lib/builders_plants.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "17_coastal_coconut_palm_textured", "archetype": "palm", "seed": 685};
const PAL = {"matMode": "textured", "primary": "#387836", "secondary": "#6e5641", "accent": "#5c3d24", "glow": "#a3e635", "primaryOpts": {"pattern": "panels", "seed": 97, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildPlantScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
