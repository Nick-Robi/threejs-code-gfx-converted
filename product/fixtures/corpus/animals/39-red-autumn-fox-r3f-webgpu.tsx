import { useMemo } from "react";
import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "39_red_autumn_fox_r3f_webgpu", "archetype": "quadruped", "seed": 939};
const PAL = {"tslPrimary": "crystal", "tslSecondary": "concrete", "tslAccent": "lava", "primary": "#bd5224", "secondary": "#2b2421", "accent": "#ede6dd", "glow": "#fbbf24", "displaceAmp": 0.018};

export default function R3fWebGpuAsset239() {
  const group = useMemo(() => buildAnimalScene(CFG, makeTslPalette(PAL)).children[0], []);
  return <primitive object={group} />;
}
