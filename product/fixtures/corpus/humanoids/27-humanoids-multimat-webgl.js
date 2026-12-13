import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "27_humanoids_multimat_webgl", "kind": "multimat", "seed": 697, "granny": false, "lineHex": "#fbbf24", "pointHex": "#b82828"};
const PAL = {"matMode": "standard", "primary": "#b4bcc6", "secondary": "#3d2e26", "accent": "#b82828", "glow": "#fbbf24"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
