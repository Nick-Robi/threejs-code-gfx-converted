import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "13_mirrored_valkyrie_guard_tsl", "archetype": "knight", "seed": 191, "scale": 0.92, "cape": true};
const PAL = {"tslPrimary": "romanPaving", "tslSecondary": "bricks", "tslAccent": "wood", "primary": "#cbd5e1", "secondary": "#334155", "accent": "#eab308", "glow": "#7dd3fc", "displaceAmp": 0.0, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildHumanoidScene(CFG, makeTslPalette(PAL));
}

export default createScene;
