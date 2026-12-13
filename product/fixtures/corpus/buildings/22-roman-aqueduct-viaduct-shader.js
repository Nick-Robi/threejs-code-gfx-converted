import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "22_roman_aqueduct_viaduct_shader", "archetype": "bridge", "seed": 1110};
const PAL = {"matMode": "shader", "primary": "#b8ac98", "secondary": "#786f61", "accent": "#8c7f6b", "glow": "#fef3c7", "primaryOpts": {"pattern": "scales", "seed": 182, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildBuildingScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
