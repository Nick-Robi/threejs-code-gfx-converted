import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "16_mediterranean_sandy_cove_physical", "archetype": "beach", "seed": 880};
const PAL = {"matMode": "physical", "primary": "#d6be8f", "secondary": "#7a6852", "accent": "#c49a6c", "glow": "#7dd3fc", "primaryOpts": {"pattern": "panels", "seed": 136, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildEnvironmentScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
