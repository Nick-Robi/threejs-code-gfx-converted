import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "19_pacific_green_sea_turtle_lambert", "archetype": "turtle", "seed": 1295};
const PAL = {"matMode": "lambert", "primary": "#46633d", "secondary": "#5e6e4a", "accent": "#9c8d62", "glow": "#34d399", "primaryOpts": {"pattern": "bricks", "seed": 219, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildAnimalScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
