import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "20_nara_five_tier_pagoda_toon", "archetype": "pagoda", "seed": 1100};
const PAL = {"matMode": "toon", "primary": "#dcd4c4", "secondary": "#5c4a3d", "accent": "#3d2f28", "glow": "#fbbf24", "primaryOpts": {"pattern": "bricks", "seed": 180, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildBuildingScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
