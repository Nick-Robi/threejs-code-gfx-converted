import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "28_buildings_parametric_webgl", "kind": "parametric", "seed": 2468, "granny": false, "lineHex": "#fef3c7", "pointHex": "#c9b99b"};
const PAL = {"matMode": "physical", "primary": "#dfd6c7", "secondary": "#a89d8a", "accent": "#c9b99b", "glow": "#fef3c7"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
