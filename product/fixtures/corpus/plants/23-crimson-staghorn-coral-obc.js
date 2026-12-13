import { buildPlantScene } from "../lib/builders_plants.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "23_crimson_staghorn_coral_obc", "archetype": "coral", "seed": 715};
const PAL = {"matMode": "obc", "primary": "#cc4b57", "secondary": "#3f464d", "accent": "#f97316", "glow": "#22d3ee", "primaryOpts": {"pattern": "stripes", "seed": 103, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildPlantScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
