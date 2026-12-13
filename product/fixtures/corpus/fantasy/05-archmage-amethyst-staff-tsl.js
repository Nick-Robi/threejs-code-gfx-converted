import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "05_archmage_amethyst_staff_tsl", "archetype": "staff", "seed": 2095, "scale": 0.92};
const PAL = {"tslPrimary": "ice", "tslSecondary": "karstRock", "tslAccent": "crystal", "primary": "#5c3e26", "secondary": "#3d291a", "accent": "#c99b3b", "glow": "#a855f7", "displaceAmp": 0.016, "scale": 5.2, "iridescence": 0.45};

export function createScene() {
  return buildFantasyScene(CFG, makeTslPalette(PAL));
}

export default createScene;
