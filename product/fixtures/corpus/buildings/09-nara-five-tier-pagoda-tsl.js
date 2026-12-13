import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "09_nara_five_tier_pagoda_tsl", "archetype": "pagoda", "seed": 1283, "scale": 0.92};
const PAL = {"tslPrimary": "romanPaving", "tslSecondary": "bricks", "tslAccent": "wood", "primary": "#dcd4c4", "secondary": "#5c4a3d", "accent": "#3d2f28", "glow": "#fbbf24", "displaceAmp": 0.0, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildBuildingScene(CFG, makeTslPalette(PAL));
}

export default createScene;
