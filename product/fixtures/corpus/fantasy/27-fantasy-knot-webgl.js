import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "27_fantasy_knot_webgl", "kind": "knot", "seed": 3777, "granny": true, "lineHex": "#38bdf8", "pointHex": "#c89b3c"};
const PAL = {"matMode": "standard", "primary": "#94a3b8", "secondary": "#2b2522", "accent": "#c89b3c", "glow": "#38bdf8"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
