import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "17_obsidian_citadel_fortress_textured", "archetype": "castle", "seed": 1085};
const PAL = {"matMode": "textured", "primary": "#3a3e47", "secondary": "#22252b", "accent": "#7c2d12", "glow": "#f97316", "primaryOpts": {"pattern": "stripes", "seed": 177, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildBuildingScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
