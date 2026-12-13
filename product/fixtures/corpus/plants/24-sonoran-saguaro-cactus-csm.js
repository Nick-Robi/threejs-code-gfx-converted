import { buildPlantScene } from "../lib/builders_plants.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "24_sonoran_saguaro_cactus_csm", "archetype": "succulent", "seed": 720};
const PAL = {"matMode": "csm", "primary": "#3e7845", "secondary": "#52463a", "accent": "#b85d38", "glow": "#86efac", "primaryOpts": {"pattern": "scales", "seed": 104, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildPlantScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
