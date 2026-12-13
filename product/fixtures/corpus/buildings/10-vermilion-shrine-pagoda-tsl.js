import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "10_vermilion_shrine_pagoda_tsl", "archetype": "pagoda", "seed": 1290, "scale": 0.98};
const PAL = {"tslPrimary": "runic", "tslSecondary": "concrete", "tslAccent": "patinaBronze", "primary": "#a82824", "secondary": "#473b32", "accent": "#2b3038", "glow": "#fde047", "displaceAmp": 0.0, "scale": 5.2, "iridescence": 0.0};

export function createScene() {
  return buildBuildingScene(CFG, makeTslPalette(PAL));
}

export default createScene;
