import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "10_coastal_limestone_bridge_tsl", "archetype": "arch", "seed": 1010, "scale": 0.98};
const PAL = {"tslPrimary": "romanPaving", "tslSecondary": "bricks", "tslAccent": "wood", "primary": "#a8a08e", "secondary": "#5e5b52", "accent": "#6e8259", "glow": "#e7e5e4", "displaceAmp": 0.0, "scale": 5.2, "iridescence": 0.0};

export function createScene() {
  return buildEnvironmentScene(CFG, makeTslPalette(PAL));
}

export default createScene;
