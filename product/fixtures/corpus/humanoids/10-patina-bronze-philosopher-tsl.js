import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "10_patina_bronze_philosopher_tsl", "archetype": "statue", "seed": 170, "scale": 0.98};
const PAL = {"tslPrimary": "lava", "tslSecondary": "concrete", "tslAccent": "crystal", "primary": "#7d5c3b", "secondary": "#3a4542", "accent": "#2f7a68", "glow": "#99f6e4", "displaceAmp": 0.014, "scale": 5.2, "iridescence": 0.0};

export function createScene() {
  return buildHumanoidScene(CFG, makeTslPalette(PAL));
}

export default createScene;
