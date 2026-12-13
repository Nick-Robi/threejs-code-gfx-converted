import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "09_carrara_marble_bust_tsl", "archetype": "statue", "seed": 163, "scale": 0.92};
const PAL = {"tslPrimary": "sand", "tslSecondary": "karstRock", "tslAccent": "roughClay", "primary": "#e8e3dc", "secondary": "#8c847a", "accent": "#b89640", "glow": "#fde68a", "displaceAmp": 0.0, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildHumanoidScene(CFG, makeTslPalette(PAL));
}

export default createScene;
