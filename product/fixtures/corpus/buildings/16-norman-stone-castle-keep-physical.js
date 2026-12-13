import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "16_norman_stone_castle_keep_physical", "archetype": "castle", "seed": 1080};
const PAL = {"matMode": "physical", "primary": "#7a7c7d", "secondary": "#4c4f52", "accent": "#354a6b", "glow": "#fbbf24", "primaryOpts": {"pattern": "bricks", "seed": 176, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildBuildingScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
