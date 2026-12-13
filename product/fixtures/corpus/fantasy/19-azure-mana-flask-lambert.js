import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "19_azure_mana_flask_lambert", "archetype": "potion", "seed": 1695};
const PAL = {"matMode": "lambert", "primary": "#2563eb", "secondary": "#5c422c", "accent": "#cbd5e1", "glow": "#38bdf8", "primaryOpts": {"pattern": "scales", "seed": 299, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildFantasyScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
