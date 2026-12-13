import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "22_amethyst_mana_cluster_shader", "archetype": "crystal", "seed": 1710};
const PAL = {"matMode": "shader", "primary": "#4c1d95", "secondary": "#292b33", "accent": "#a855f7", "glow": "#c084fc", "primaryOpts": {"pattern": "stripes", "seed": 302, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildFantasyScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
