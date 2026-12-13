import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "15_skinned_panther_stalker_standard", "archetype": "quadruped", "seed": 1275, "morph": false};
const PAL = {"matMode": "standard", "primary": "#282b33", "secondary": "#181a20", "accent": "#4b5263", "glow": "#facc15", "primaryOpts": {"pattern": "bricks", "seed": 215, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildAnimalScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
