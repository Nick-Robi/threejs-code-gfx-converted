import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "25_botanical_glass_conservatory_physical", "archetype": "dome", "seed": 1125};
const PAL = {"matMode": "physical", "primary": "#d4dcd8", "secondary": "#3b5246", "accent": "#8c6d3b", "glow": "#86efac", "primaryOpts": {"pattern": "stripes", "seed": 185, "vertexColors": false, "iridescence": 0.65}};

export function createScene() {
  return buildBuildingScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
