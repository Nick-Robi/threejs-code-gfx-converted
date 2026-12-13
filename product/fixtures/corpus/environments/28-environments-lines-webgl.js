import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "28_environments_lines_webgl", "kind": "lines", "seed": 2028, "granny": true, "lineHex": "#fed7aa", "pointHex": "#d18456"};
const PAL = {"matMode": "physical", "primary": "#a64f33", "secondary": "#6b3324", "accent": "#d18456", "glow": "#fed7aa"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
