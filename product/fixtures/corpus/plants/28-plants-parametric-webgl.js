import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "28_plants_parametric_webgl", "kind": "parametric", "seed": 1588, "granny": false, "lineHex": "#fde047", "pointHex": "#d97706"};
const PAL = {"matMode": "physical", "primary": "#b84325", "secondary": "#4a3328", "accent": "#d97706", "glow": "#fde047"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
