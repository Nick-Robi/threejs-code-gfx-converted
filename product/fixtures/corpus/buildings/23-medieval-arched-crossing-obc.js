import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "23_medieval_arched_crossing_obc", "archetype": "bridge", "seed": 1115};
const PAL = {"matMode": "obc", "primary": "#7f8285", "secondary": "#4c5054", "accent": "#665c4e", "glow": "#e5e7eb", "primaryOpts": {"pattern": "panels", "seed": 183, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildBuildingScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
