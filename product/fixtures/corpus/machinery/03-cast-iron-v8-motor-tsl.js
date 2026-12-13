import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "03_cast_iron_v8_motor_tsl", "archetype": "engine", "seed": 1801, "scale": 1.04};
const PAL = {"tslPrimary": "sand", "tslSecondary": "karstRock", "tslAccent": "roughClay", "primary": "#525b66", "secondary": "#272c33", "accent": "#b86b28", "glow": "#fb923c", "displaceAmp": 0.0, "scale": 3.9, "iridescence": 0.0};

export function createScene() {
  return buildMachineryScene(CFG, makeTslPalette(PAL));
}

export default createScene;
