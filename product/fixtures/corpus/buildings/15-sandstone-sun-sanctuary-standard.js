import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "15_sandstone_sun_sanctuary_standard", "archetype": "temple", "seed": 1075};
const PAL = {"matMode": "standard", "primary": "#c79f6b", "secondary": "#7a5e3f", "accent": "#d49831", "glow": "#fde68a", "primaryOpts": {"pattern": "panels", "seed": 175, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildBuildingScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
