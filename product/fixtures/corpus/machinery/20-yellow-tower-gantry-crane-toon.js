import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "20_yellow_tower_gantry_crane_toon", "archetype": "crane", "seed": 1500};
const PAL = {"matMode": "toon", "primary": "#d9a21b", "secondary": "#31363f", "accent": "#b82c24", "glow": "#fde047", "primaryOpts": {"pattern": "scales", "seed": 260, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildMachineryScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
