import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "25_sovereign_jeweled_crown_physical", "archetype": "crown", "seed": 1725};
const PAL = {"matMode": "physical", "primary": "#c9982c", "secondary": "#4c1d24", "accent": "#e5b842", "glow": "#f43f5e", "primaryOpts": {"pattern": "bricks", "seed": 305, "vertexColors": false, "iridescence": 0.65}};

export function createScene() {
  return buildFantasyScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
