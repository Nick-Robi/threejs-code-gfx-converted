import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "20_hawksbill_reef_turtle_toon", "archetype": "turtle", "seed": 1300};
const PAL = {"matMode": "toon", "primary": "#7a512d", "secondary": "#4a3e2e", "accent": "#c99646", "glow": "#2dd4bf", "primaryOpts": {"pattern": "stripes", "seed": 220, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildAnimalScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
