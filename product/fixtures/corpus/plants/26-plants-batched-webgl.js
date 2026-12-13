import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "26_plants_batched_webgl", "kind": "batched", "seed": 1566, "granny": false, "lineHex": "#fde68a", "pointHex": "#f5f5f4"};
const PAL = {"matMode": "standard", "primary": "#b82828", "secondary": "#e3d9c8", "accent": "#f5f5f4", "glow": "#fde68a"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
