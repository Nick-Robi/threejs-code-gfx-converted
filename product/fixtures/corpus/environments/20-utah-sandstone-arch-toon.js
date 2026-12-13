import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "20_utah_sandstone_arch_toon", "archetype": "arch", "seed": 900};
const PAL = {"matMode": "toon", "primary": "#b86239", "secondary": "#783f25", "accent": "#d98b5b", "glow": "#fed7aa", "primaryOpts": {"pattern": "panels", "seed": 140, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildEnvironmentScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
