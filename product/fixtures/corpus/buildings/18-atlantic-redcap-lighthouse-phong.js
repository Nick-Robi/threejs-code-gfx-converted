import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "18_atlantic_redcap_lighthouse_phong", "archetype": "lighthouse", "seed": 1090};
const PAL = {"matMode": "phong", "primary": "#eaecef", "secondary": "#646a72", "accent": "#c42b2b", "glow": "#fef08a", "primaryOpts": {"pattern": "scales", "seed": 178, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildBuildingScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
