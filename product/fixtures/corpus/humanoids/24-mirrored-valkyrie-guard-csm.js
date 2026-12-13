import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "24_mirrored_valkyrie_guard_csm", "archetype": "knight", "seed": 320, "mirrorLimb": false};
const PAL = {"matMode": "csm", "primary": "#cbd5e1", "secondary": "#334155", "accent": "#eab308", "glow": "#7dd3fc", "primaryOpts": {"pattern": "bricks", "seed": 24, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildHumanoidScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
