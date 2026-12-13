import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "27_environments_knot_webgl", "kind": "knot", "seed": 2017, "granny": true, "lineHex": "#bbf7d0", "pointHex": "#7a8f52"};
const PAL = {"matMode": "standard", "primary": "#4d6e3f", "secondary": "#54473a", "accent": "#7a8f52", "glow": "#bbf7d0"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
