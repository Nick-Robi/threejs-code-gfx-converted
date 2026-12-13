import { buildPlantScene } from "../lib/builders_plants.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "15_alpine_spruce_conifer_standard", "archetype": "tree", "seed": 675};
const PAL = {"matMode": "standard", "primary": "#1f4f38", "secondary": "#3e2e22", "accent": "#3b7a57", "glow": "#86efac", "primaryOpts": {"pattern": "stripes", "seed": 95, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildPlantScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
