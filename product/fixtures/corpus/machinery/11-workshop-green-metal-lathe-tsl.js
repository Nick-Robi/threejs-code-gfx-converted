import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "11_workshop_green_metal_lathe_tsl", "archetype": "lathe", "seed": 1857, "scale": 1.04};
const PAL = {"tslPrimary": "wood", "tslSecondary": "bark", "tslAccent": "rust", "primary": "#2e634b", "secondary": "#262c30", "accent": "#b8c0c8", "glow": "#86efac", "displaceAmp": 0.0, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildMachineryScene(CFG, makeTslPalette(PAL));
}

export default createScene;
