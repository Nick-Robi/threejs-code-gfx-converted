import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "04_cobalt_scout_droid_tsl", "archetype": "robot", "seed": 128, "scale": 1.1};
const PAL = {"tslPrimary": "karstRock", "tslSecondary": "concrete", "tslAccent": "scales", "primary": "#2d5d8c", "secondary": "#1d2633", "accent": "#94a3b8", "glow": "#38bdf8", "displaceAmp": 0.015, "scale": 4.55, "iridescence": 0.0};

export function createScene() {
  return buildHumanoidScene(CFG, makeTslPalette(PAL));
}

export default createScene;
