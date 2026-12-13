import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "19_granite_cliff_beacon_lambert", "archetype": "lighthouse", "seed": 1095};
const PAL = {"matMode": "lambert", "primary": "#9e988c", "secondary": "#524f49", "accent": "#1d4ed8", "glow": "#fde047", "primaryOpts": {"pattern": "panels", "seed": 179, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildBuildingScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
