import { useMemo } from "react";
import { buildPlantScene } from "../lib/builders_plants.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "40_autumn_crimson_maple_r3f_webgpu", "archetype": "tree", "seed": 820};
const PAL = {"tslPrimary": "marble", "tslSecondary": "bricks", "tslAccent": "patinaBronze", "primary": "#b84325", "secondary": "#4a3328", "accent": "#d97706", "glow": "#fde047", "displaceAmp": 0.0};

export default function R3fWebGpuAsset120() {
  const group = useMemo(() => buildPlantScene(CFG, makeTslPalette(PAL)).children[0], []);
  return <primitive object={group} />;
}
