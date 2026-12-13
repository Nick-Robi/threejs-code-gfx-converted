import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "28_animals_lines_webgl", "kind": "lines", "seed": 2908, "granny": true, "lineHex": "#fde68a", "pointHex": "#c7b89e"};
const PAL = {"matMode": "physical", "primary": "#7a583b", "secondary": "#453224", "accent": "#c7b89e", "glow": "#fde68a"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
