import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "12_obsidian_arcane_sentinel_tsl", "archetype": "sentinel", "seed": 184, "scale": 1.1};
const PAL = {"tslPrimary": "ice", "tslSecondary": "karstRock", "tslAccent": "crystal", "primary": "#2b2f3c", "secondary": "#181a24", "accent": "#8b5cf6", "glow": "#c084fc", "displaceAmp": 0.016, "scale": 3.25, "iridescence": 0.45};

export function createScene() {
  return buildHumanoidScene(CFG, makeTslPalette(PAL));
}

export default createScene;
