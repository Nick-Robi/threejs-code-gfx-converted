import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "17_black_sand_volcanic_shore_textured", "archetype": "beach", "seed": 885};
const PAL = {"matMode": "textured", "primary": "#2b2e33", "secondary": "#1c1e22", "accent": "#525861", "glow": "#38bdf8", "primaryOpts": {"pattern": "bricks", "seed": 137, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildEnvironmentScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
