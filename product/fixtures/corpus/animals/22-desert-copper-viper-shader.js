import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeWebGlPalette } from "../lib/webgl_materials.js";

const CFG = {"name": "22_desert_copper_viper_shader", "archetype": "serpent", "seed": 1310};
const PAL = {"matMode": "shader", "primary": "#9e5c34", "secondary": "#5c341f", "accent": "#d4a66a", "glow": "#fb923c", "primaryOpts": {"pattern": "panels", "seed": 222, "vertexColors": false, "iridescence": 0.0}};

export function createScene() {
  return buildAnimalScene(CFG, makeWebGlPalette(PAL));
}

export default createScene;
