import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "26_humanoids_batched_webgl", "kind": "batched", "seed": 686, "granny": false, "lineHex": "#38bdf8", "pointHex": "#c88a2e"};
const PAL = {"matMode": "standard", "primary": "#8d99a8", "secondary": "#353c45", "accent": "#c88a2e", "glow": "#38bdf8"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
