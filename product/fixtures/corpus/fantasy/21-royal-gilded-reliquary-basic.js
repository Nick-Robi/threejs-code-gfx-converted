import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "21_royal_gilded_reliquary_basic", "archetype": "chest", "seed": 1705};
const PAL = {"matMode": "basic", "primary": "#4d2b3a", "secondary": "#261c22", "accent": "#d4a838", "glow": "#facc15", "primaryOpts": {"pattern": "bricks", "seed": 301, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildFantasyScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
