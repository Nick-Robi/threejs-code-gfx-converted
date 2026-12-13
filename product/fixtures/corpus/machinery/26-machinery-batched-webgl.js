import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "26_machinery_batched_webgl", "kind": "batched", "seed": 3326, "granny": false, "lineHex": "#38bdf8", "pointHex": "#94a3b8"};
const PAL = {"matMode": "standard", "primary": "#d96b1f", "secondary": "#2b3038", "accent": "#94a3b8", "glow": "#38bdf8"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
