import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "22_mossy_granite_boulders_shader", "archetype": "rock", "seed": 910};
const PAL = {"matMode": "shader", "primary": "#646b68", "secondary": "#404543", "accent": "#4e703b", "glow": "#a7f3d0", "primaryOpts": {"pattern": "stripes", "seed": 142, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildEnvironmentScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
