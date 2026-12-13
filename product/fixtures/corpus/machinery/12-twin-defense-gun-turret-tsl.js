import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "12_twin_defense_gun_turret_tsl", "archetype": "turret", "seed": 1864, "scale": 1.1};
const PAL = {"tslPrimary": "karstRock", "tslSecondary": "concrete", "tslAccent": "scales", "primary": "#475569", "secondary": "#1f242c", "accent": "#d97706", "glow": "#38bdf8", "displaceAmp": 0.015, "scale": 3.25, "iridescence": 0.45};

export function createScene() {
  return buildMachineryScene(CFG, makeTslPalette(PAL));
}

export default createScene;
