import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "23_terraced_mesa_outcrop_obc", "archetype": "rock", "seed": 915};
const PAL = {"matMode": "obc", "primary": "#9c5938", "secondary": "#613a27", "accent": "#c78654", "glow": "#fde68a", "primaryOpts": {"pattern": "scales", "seed": 143, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildEnvironmentScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
