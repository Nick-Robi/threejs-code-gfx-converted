import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "28_vehicles_lines_webgl", "kind": "lines", "seed": 1148, "granny": true, "lineHex": "#fbbf24", "pointHex": "#9ca3af"};
const PAL = {"matMode": "physical", "primary": "#b87936", "secondary": "#2c2824", "accent": "#9ca3af", "glow": "#fbbf24"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
