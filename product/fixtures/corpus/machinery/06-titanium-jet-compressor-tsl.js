import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "06_titanium_jet_compressor_tsl", "archetype": "turbine", "seed": 1822, "scale": 0.98};
const PAL = {"tslPrimary": "ice", "tslSecondary": "karstRock", "tslAccent": "crystal", "primary": "#8a96a3", "secondary": "#2b313a", "accent": "#d97706", "glow": "#fb923c", "displaceAmp": 0.016, "scale": 2.6, "iridescence": 0.0};

export function createScene() {
  return buildMachineryScene(CFG, makeTslPalette(PAL));
}

export default createScene;
