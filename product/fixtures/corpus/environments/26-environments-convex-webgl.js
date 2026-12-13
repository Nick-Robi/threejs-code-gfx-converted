import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "26_environments_convex_webgl", "kind": "convex", "seed": 2006, "granny": true, "lineHex": "#e2e8f0", "pointHex": "#9ca3af"};
const PAL = {"matMode": "standard", "primary": "#6e7378", "secondary": "#484d52", "accent": "#9ca3af", "glow": "#e2e8f0"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
