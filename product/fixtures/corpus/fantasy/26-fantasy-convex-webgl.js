import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "26_fantasy_convex_webgl", "kind": "convex", "seed": 3766, "granny": true, "lineHex": "#fbbf24", "pointHex": "#d49b42"};
const PAL = {"matMode": "standard", "primary": "#b87a32", "secondary": "#322b26", "accent": "#d49b42", "glow": "#fbbf24"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
