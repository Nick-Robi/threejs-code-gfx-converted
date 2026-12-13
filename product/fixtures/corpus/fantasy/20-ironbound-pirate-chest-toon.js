import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "20_ironbound_pirate_chest_toon", "archetype": "chest", "seed": 1700};
const PAL = {"matMode": "toon", "primary": "#6b4426", "secondary": "#2e241c", "accent": "#b88a32", "glow": "#fde047", "primaryOpts": {"pattern": "panels", "seed": 300, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildFantasyScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
