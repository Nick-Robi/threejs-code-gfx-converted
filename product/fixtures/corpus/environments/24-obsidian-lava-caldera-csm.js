import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "24_obsidian_lava_caldera_csm", "archetype": "volcano", "seed": 920};
const PAL = {"matMode": "csm", "primary": "#29272b", "secondary": "#1a181c", "accent": "#7c2d12", "glow": "#f97316", "primaryOpts": {"pattern": "panels", "seed": 144, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildEnvironmentScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
