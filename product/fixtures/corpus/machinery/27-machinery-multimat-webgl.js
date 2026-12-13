import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "27_machinery_multimat_webgl", "kind": "multimat", "seed": 3337, "granny": false, "lineHex": "#22d3ee", "pointHex": "#0284c7"};
const PAL = {"matMode": "standard", "primary": "#cbd5e1", "secondary": "#334155", "accent": "#0284c7", "glow": "#22d3ee"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
