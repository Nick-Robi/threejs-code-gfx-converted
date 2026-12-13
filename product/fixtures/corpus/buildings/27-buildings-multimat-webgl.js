import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "27_buildings_multimat_webgl", "kind": "multimat", "seed": 2457, "granny": false, "lineHex": "#fde047", "pointHex": "#b88a34"};
const PAL = {"matMode": "standard", "primary": "#c9bda8", "secondary": "#575046", "accent": "#b88a34", "glow": "#fde047"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
