import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "18_crimson_health_elixir_phong", "archetype": "potion", "seed": 1690};
const PAL = {"matMode": "phong", "primary": "#b8242e", "secondary": "#5c422c", "accent": "#c99636", "glow": "#f43f5e", "primaryOpts": {"pattern": "stripes", "seed": 298, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildFantasyScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
