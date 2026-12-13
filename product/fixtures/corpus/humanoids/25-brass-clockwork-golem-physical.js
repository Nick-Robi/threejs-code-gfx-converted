import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "25_brass_clockwork_golem_physical", "archetype": "robot", "seed": 325};
const PAL = {"matMode": "physical", "primary": "#8f6a34", "secondary": "#362b22", "accent": "#d99d3b", "glow": "#fb923c", "primaryOpts": {"pattern": "stripes", "seed": 25, "vertexColors": false, "iridescence": 0.65}};

export function createScene() {
  return buildHumanoidScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
