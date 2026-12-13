import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "17_druid_emerald_gnarl_staff_textured", "archetype": "staff", "seed": 1685};
const PAL = {"matMode": "textured", "primary": "#4a3826", "secondary": "#2f2419", "accent": "#65a30d", "glow": "#34d399", "primaryOpts": {"pattern": "bricks", "seed": 297, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildFantasyScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
