import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "15_cobalt_scout_droid_standard", "archetype": "robot", "seed": 275};
const PAL = {"matMode": "standard", "primary": "#2d5d8c", "secondary": "#1d2633", "accent": "#94a3b8", "glow": "#38bdf8", "primaryOpts": {"pattern": "panels", "seed": 15, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildHumanoidScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
