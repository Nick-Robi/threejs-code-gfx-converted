import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "11_amethyst_mana_cluster_tsl", "archetype": "crystal", "seed": 2137, "scale": 1.04};
const PAL = {"tslPrimary": "karstRock", "tslSecondary": "concrete", "tslAccent": "scales", "primary": "#4c1d95", "secondary": "#292b33", "accent": "#a855f7", "glow": "#c084fc", "displaceAmp": 0.015, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildFantasyScene(CFG, makeTslPalette(PAL));
}

export default createScene;
