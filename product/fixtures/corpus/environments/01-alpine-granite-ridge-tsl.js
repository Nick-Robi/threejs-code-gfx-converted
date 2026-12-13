import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "01_alpine_granite_ridge_tsl", "archetype": "terrain", "seed": 947, "scale": 0.92};
const PAL = {"tslPrimary": "karstRock", "tslSecondary": "concrete", "tslAccent": "scales", "primary": "#6e7378", "secondary": "#484d52", "accent": "#9ca3af", "glow": "#e2e8f0", "displaceAmp": 0.015, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildEnvironmentScene(CFG, makeTslPalette(PAL));
}

export default createScene;
