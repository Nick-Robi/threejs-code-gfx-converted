import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "28_machinery_parametric_webgl", "kind": "parametric", "seed": 3348, "granny": false, "lineHex": "#fb923c", "pointHex": "#b86b28"};
const PAL = {"matMode": "physical", "primary": "#525b66", "secondary": "#272c33", "accent": "#b86b28", "glow": "#fb923c"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
