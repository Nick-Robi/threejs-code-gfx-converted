import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "15_crimson_templar_buckler_standard", "archetype": "shield", "seed": 1675};
const PAL = {"matMode": "standard", "primary": "#8c1f28", "secondary": "#2b2c30", "accent": "#c9a24b", "glow": "#fbbf24", "primaryOpts": {"pattern": "scales", "seed": 295, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildFantasyScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
