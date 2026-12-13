import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "26_vehicles_convex_webgl", "kind": "convex", "seed": 1126, "granny": true, "lineHex": "#fef08a", "pointHex": "#d4d8df"};
const PAL = {"matMode": "standard", "primary": "#b82026", "secondary": "#22252b", "accent": "#d4d8df", "glow": "#fef08a"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
