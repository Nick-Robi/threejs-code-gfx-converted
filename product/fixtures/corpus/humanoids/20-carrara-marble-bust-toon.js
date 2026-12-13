import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "20_carrara_marble_bust_toon", "archetype": "statue", "seed": 300, "vertexColors": false};
const PAL = {"matMode": "toon", "primary": "#e8e3dc", "secondary": "#8c847a", "accent": "#b89640", "glow": "#fde68a", "primaryOpts": {"pattern": "bricks", "seed": 20, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildHumanoidScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
