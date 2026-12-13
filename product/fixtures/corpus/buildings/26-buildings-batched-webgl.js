import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "26_buildings_batched_webgl", "kind": "batched", "seed": 2446, "granny": false, "lineHex": "#38bdf8", "pointHex": "#d97706"};
const PAL = {"matMode": "standard", "primary": "#94a0ad", "secondary": "#47525e", "accent": "#d97706", "glow": "#38bdf8"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
