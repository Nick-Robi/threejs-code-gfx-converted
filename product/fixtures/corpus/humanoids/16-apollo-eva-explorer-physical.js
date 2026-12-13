import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "16_apollo_eva_explorer_physical", "archetype": "astronaut", "seed": 280};
const PAL = {"matMode": "physical", "primary": "#e6e9ed", "secondary": "#525c68", "accent": "#d49c2f", "glow": "#60a5fa", "primaryOpts": {"pattern": "bricks", "seed": 16, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildHumanoidScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
