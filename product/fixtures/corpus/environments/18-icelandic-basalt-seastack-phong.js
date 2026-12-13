import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "18_icelandic_basalt_seastack_phong", "archetype": "seastack", "seed": 890};
const PAL = {"matMode": "phong", "primary": "#42632b", "secondary": "#262a2e", "accent": "#5b646c", "glow": "#94a3b8", "primaryOpts": {"pattern": "stripes", "seed": 138, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildEnvironmentScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
