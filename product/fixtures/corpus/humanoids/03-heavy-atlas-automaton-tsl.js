import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "03_heavy_atlas_automaton_tsl", "archetype": "robot", "seed": 121, "scale": 1.04};
const PAL = {"tslPrimary": "wood", "tslSecondary": "bark", "tslAccent": "rust", "primary": "#5b6978", "secondary": "#272e38", "accent": "#e58c1f", "glow": "#22d3ee", "displaceAmp": 0.0, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildHumanoidScene(CFG, makeTslPalette(PAL));
}

export default createScene;
