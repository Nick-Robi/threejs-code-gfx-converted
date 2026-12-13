import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "23_obsidian_arcane_sentinel_obc", "archetype": "sentinel", "seed": 315};
const PAL = {"matMode": "obc", "primary": "#2b2f3c", "secondary": "#181a24", "accent": "#8b5cf6", "glow": "#c084fc", "primaryOpts": {"pattern": "panels", "seed": 23, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildHumanoidScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
