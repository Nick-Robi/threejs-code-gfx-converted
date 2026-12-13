import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "21_coastal_limestone_bridge_basic", "archetype": "arch", "seed": 905};
const PAL = {"matMode": "basic", "primary": "#a8a08e", "secondary": "#5e5b52", "accent": "#6e8259", "glow": "#e7e5e4", "primaryOpts": {"pattern": "bricks", "seed": 141, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildEnvironmentScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
