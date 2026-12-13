import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "24_runic_waystone_portal_csm", "archetype": "portal", "seed": 1720};
const PAL = {"matMode": "csm", "primary": "#525864", "secondary": "#2e333b", "accent": "#7c3aed", "glow": "#38bdf8", "primaryOpts": {"pattern": "panels", "seed": 304, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildFantasyScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
