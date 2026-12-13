import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "07_crimson_health_elixir_tsl", "archetype": "potion", "seed": 2109, "scale": 1.04};
const PAL = {"tslPrimary": "runic", "tslSecondary": "concrete", "tslAccent": "patinaBronze", "primary": "#b8242e", "secondary": "#5c422c", "accent": "#c99636", "glow": "#f43f5e", "displaceAmp": 0.0, "scale": 3.25, "iridescence": 0.0};

export function createScene() {
  return buildFantasyScene(CFG, makeTslPalette(PAL));
}

export default createScene;
