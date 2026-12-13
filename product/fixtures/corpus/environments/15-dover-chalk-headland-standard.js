import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "15_dover_chalk_headland_standard", "archetype": "cliff", "seed": 875};
const PAL = {"matMode": "standard", "primary": "#d4d0c5", "secondary": "#8a8579", "accent": "#5c7a49", "glow": "#f5f5f4", "primaryOpts": {"pattern": "scales", "seed": 135, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildEnvironmentScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
