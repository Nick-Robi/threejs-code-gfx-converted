import { buildSpecialFeatureScene } from "../lib/special_cases.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "27_animals_knot_webgl", "kind": "knot", "seed": 2897, "granny": true, "lineHex": "#fbbf24", "pointHex": "#ede6dd"};
const PAL = {"matMode": "standard", "primary": "#bd5224", "secondary": "#2b2421", "accent": "#ede6dd", "glow": "#fbbf24"};

export function createScene() {
  return buildSpecialFeatureScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
