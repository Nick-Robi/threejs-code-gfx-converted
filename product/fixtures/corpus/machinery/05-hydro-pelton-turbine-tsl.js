import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "05_hydro_pelton_turbine_tsl", "archetype": "turbine", "seed": 1815, "scale": 0.92};
const PAL = {"tslPrimary": "patinaBronze", "tslSecondary": "marble", "tslAccent": "rust", "primary": "#466278", "secondary": "#262f38", "accent": "#b88a32", "glow": "#38bdf8", "displaceAmp": 0.0, "scale": 5.2, "iridescence": 0.45};

export function createScene() {
  return buildMachineryScene(CFG, makeTslPalette(PAL));
}

export default createScene;
