import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "28_fantasy_lines_webgl", "kind": "lines", "seed": 3788, "granny": true, "lineHex": "#f97316", "pointHex": "#d4982a"};
const PAL = {"matMode": "physical", "primary": "#b8bfc7", "secondary": "#38221e", "accent": "#d4982a", "glow": "#f97316"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
