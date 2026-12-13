import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "15_chrome_blower_race_v8_standard", "archetype": "engine", "seed": 1475};
const PAL = {"matMode": "standard", "primary": "#94a3b8", "secondary": "#242930", "accent": "#c92b2b", "glow": "#f97316", "primaryOpts": {"pattern": "stripes", "seed": 255, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildMachineryScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
