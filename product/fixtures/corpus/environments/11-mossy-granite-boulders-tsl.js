import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "11_mossy_granite_boulders_tsl", "archetype": "rock", "seed": 1017, "scale": 1.04};
const PAL = {"tslPrimary": "runic", "tslSecondary": "concrete", "tslAccent": "patinaBronze", "primary": "#646b68", "secondary": "#404543", "accent": "#4e703b", "glow": "#a7f3d0", "displaceAmp": 0.0, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildEnvironmentScene(CFG, makeTslPalette(PAL));
}

export default createScene;
