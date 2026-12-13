import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "21_vermilion_shrine_pagoda_basic", "archetype": "pagoda", "seed": 1105};
const PAL = {"matMode": "basic", "primary": "#a82824", "secondary": "#473b32", "accent": "#2b3038", "glow": "#fde047", "primaryOpts": {"pattern": "stripes", "seed": 181, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildBuildingScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
