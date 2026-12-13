import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "21_patina_bronze_philosopher_basic", "archetype": "statue", "seed": 305, "vertexColors": false};
const PAL = {"matMode": "basic", "primary": "#7d5c3b", "secondary": "#3a4542", "accent": "#2f7a68", "glow": "#99f6e4", "primaryOpts": {"pattern": "stripes", "seed": 21, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildHumanoidScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
