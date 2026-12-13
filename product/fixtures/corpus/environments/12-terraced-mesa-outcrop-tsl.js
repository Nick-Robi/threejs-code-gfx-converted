import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "12_terraced_mesa_outcrop_tsl", "archetype": "rock", "seed": 1024, "scale": 1.1};
const PAL = {"tslPrimary": "rust", "tslSecondary": "concrete", "tslAccent": "patinaBronze", "primary": "#9c5938", "secondary": "#613a27", "accent": "#c78654", "glow": "#fde68a", "displaceAmp": 0.0, "scale": 3.25, "iridescence": 0.45};

export function createScene() {
  return buildEnvironmentScene(CFG, makeTslPalette(PAL));
}

export default createScene;
