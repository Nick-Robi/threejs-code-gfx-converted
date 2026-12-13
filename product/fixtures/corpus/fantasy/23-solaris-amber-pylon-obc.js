import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "23_solaris_amber_pylon_obc", "archetype": "crystal", "seed": 1715};
const PAL = {"matMode": "obc", "primary": "#b45309", "secondary": "#2b2926", "accent": "#f59e0b", "glow": "#fde047", "primaryOpts": {"pattern": "scales", "seed": 303, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildFantasyScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
