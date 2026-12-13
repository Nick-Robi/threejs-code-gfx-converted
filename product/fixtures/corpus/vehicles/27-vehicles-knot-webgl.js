import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "27_vehicles_knot_webgl", "kind": "knot", "seed": 1137, "granny": true, "lineHex": "#fef9c3", "pointHex": "#e5a932"};
const PAL = {"matMode": "standard", "primary": "#1f6f4a", "secondary": "#1f2428", "accent": "#e5a932", "glow": "#fef9c3"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
