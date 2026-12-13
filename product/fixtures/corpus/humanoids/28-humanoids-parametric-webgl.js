import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "28_humanoids_parametric_webgl", "kind": "parametric", "seed": 708, "granny": false, "lineHex": "#22d3ee", "pointHex": "#e58c1f"};
const PAL = {"matMode": "physical", "primary": "#5b6978", "secondary": "#272e38", "accent": "#e58c1f", "glow": "#22d3ee"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
