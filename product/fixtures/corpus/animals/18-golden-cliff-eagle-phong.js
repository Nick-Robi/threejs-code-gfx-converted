import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "18_golden_cliff_eagle_phong", "archetype": "bird", "seed": 1290};
const PAL = {"matMode": "phong", "primary": "#593e28", "secondary": "#2e2016", "accent": "#d49b2a", "glow": "#facc15", "primaryOpts": {"pattern": "panels", "seed": 218, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildAnimalScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
