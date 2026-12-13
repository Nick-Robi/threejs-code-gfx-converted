import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "27_plants_multimat_webgl", "kind": "multimat", "seed": 1577, "granny": false, "lineHex": "#bef264", "pointHex": "#7cb342"};
const PAL = {"matMode": "standard", "primary": "#3a6e32", "secondary": "#4d3826", "accent": "#7cb342", "glow": "#bef264"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
