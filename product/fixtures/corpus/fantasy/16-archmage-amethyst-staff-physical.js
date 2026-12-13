import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "16_archmage_amethyst_staff_physical", "archetype": "staff", "seed": 1680};
const PAL = {"matMode": "physical", "primary": "#5c3e26", "secondary": "#3d291a", "accent": "#c99b3b", "glow": "#a855f7", "primaryOpts": {"pattern": "panels", "seed": 296, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildFantasyScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
