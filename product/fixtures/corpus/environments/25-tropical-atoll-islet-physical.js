import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "25_tropical_atoll_islet_physical", "archetype": "island", "seed": 925};
const PAL = {"matMode": "physical", "primary": "#c9b382", "secondary": "#477838", "accent": "#8f7a5b", "glow": "#38bdf8", "primaryOpts": {"pattern": "bricks", "seed": 145, "vertexColors": false, "iridescence": 0.65}};

export function createScene() {
  return buildEnvironmentScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
