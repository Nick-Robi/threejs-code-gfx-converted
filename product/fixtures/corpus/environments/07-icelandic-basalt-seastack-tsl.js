import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "07_icelandic_basalt_seastack_tsl", "archetype": "seastack", "seed": 989, "scale": 1.04};
const PAL = {"tslPrimary": "lava", "tslSecondary": "concrete", "tslAccent": "crystal", "primary": "#42632b", "secondary": "#262a2e", "accent": "#5b646c", "glow": "#94a3b8", "displaceAmp": 0.014, "scale": 3.25, "iridescence": 0.0};

export function createScene() {
  return buildEnvironmentScene(CFG, makeTslPalette(PAL));
}

export default createScene;
