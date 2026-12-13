import { useMemo } from "react";
import { buildAnimalScene } from "../lib/builders_animals.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "40_royal_highland_stag_r3f_webgpu", "archetype": "quadruped", "seed": 940};
const PAL = {"tslPrimary": "foliage", "tslSecondary": "bark", "tslAccent": "wood", "primary": "#7a583b", "secondary": "#453224", "accent": "#c7b89e", "glow": "#fde68a", "displaceAmp": 0.0};

export default function R3fWebGpuAsset240() {
  const group = useMemo(() => buildAnimalScene(CFG, makeTslPalette(PAL)).children[0], []);
  return <primitive object={group} />;
}
