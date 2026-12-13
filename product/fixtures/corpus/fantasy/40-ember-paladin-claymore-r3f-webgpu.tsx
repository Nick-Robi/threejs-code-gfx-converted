import { useMemo } from "react";
import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "40_ember_paladin_claymore_r3f_webgpu", "archetype": "sword", "seed": 1020};
const PAL = {"tslPrimary": "ice", "tslSecondary": "karstRock", "tslAccent": "crystal", "primary": "#b8bfc7", "secondary": "#38221e", "accent": "#d4982a", "glow": "#f97316", "displaceAmp": 0.016};

export default function R3fWebGpuAsset320() {
  const group = useMemo(() => buildFantasyScene(CFG, makeTslPalette(PAL)).children[0], []);
  return <primitive object={group} />;
}
