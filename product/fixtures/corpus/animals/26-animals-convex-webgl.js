import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "26_animals_convex_webgl", "kind": "convex", "seed": 2886, "granny": true, "lineHex": "#fde047", "pointHex": "#949aa3"};
const PAL = {"matMode": "standard", "primary": "#696e75", "secondary": "#3c4047", "accent": "#949aa3", "glow": "#fde047"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
