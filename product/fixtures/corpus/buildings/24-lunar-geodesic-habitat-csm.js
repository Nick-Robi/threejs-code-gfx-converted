import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "24_lunar_geodesic_habitat_csm", "archetype": "dome", "seed": 1120};
const PAL = {"matMode": "csm", "primary": "#cbd5e1", "secondary": "#475569", "accent": "#ea580c", "glow": "#38bdf8", "primaryOpts": {"pattern": "bricks", "seed": 184, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildBuildingScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
