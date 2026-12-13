import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "17_mars_orbital_specialist_textured", "archetype": "astronaut", "seed": 285};
const PAL = {"matMode": "textured", "primary": "#d96b27", "secondary": "#2b3038", "accent": "#e2b243", "glow": "#7dd3fc", "primaryOpts": {"pattern": "stripes", "seed": 17, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildHumanoidScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
