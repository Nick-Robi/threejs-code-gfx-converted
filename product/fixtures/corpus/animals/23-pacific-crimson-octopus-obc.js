import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "23_pacific_crimson_octopus_obc", "archetype": "octopus", "seed": 1315};
const PAL = {"matMode": "obc", "primary": "#a83834", "secondary": "#6e2524", "accent": "#d97a54", "glow": "#fb7185", "primaryOpts": {"pattern": "bricks", "seed": 223, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildAnimalScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
