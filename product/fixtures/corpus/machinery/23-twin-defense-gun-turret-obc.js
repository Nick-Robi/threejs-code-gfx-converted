import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "23_twin_defense_gun_turret_obc", "archetype": "turret", "seed": 1515};
const PAL = {"matMode": "obc", "primary": "#475569", "secondary": "#1f242c", "accent": "#d97706", "glow": "#38bdf8", "primaryOpts": {"pattern": "stripes", "seed": 263, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildMachineryScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
