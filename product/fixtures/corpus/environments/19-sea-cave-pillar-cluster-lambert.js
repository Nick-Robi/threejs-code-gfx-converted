import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "19_sea_cave_pillar_cluster_lambert", "archetype": "seastack", "seed": 895};
const PAL = {"matMode": "lambert", "primary": "#5c6469", "secondary": "#2e353b", "accent": "#78858c", "glow": "#bae6fd", "primaryOpts": {"pattern": "scales", "seed": 139, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildEnvironmentScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
