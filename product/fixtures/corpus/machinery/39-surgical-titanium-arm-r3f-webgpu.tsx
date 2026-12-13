import { useMemo } from "react";
import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "39_surgical_titanium_arm_r3f_webgpu", "archetype": "robotarm", "seed": 979};
const PAL = {"tslPrimary": "sand", "tslSecondary": "karstRock", "tslAccent": "roughClay", "primary": "#cbd5e1", "secondary": "#334155", "accent": "#0284c7", "glow": "#22d3ee", "displaceAmp": 0.0};

export default function R3fWebGpuAsset279() {
  const group = useMemo(() => buildMachineryScene(CFG, makeTslPalette(PAL)).children[0], []);
  return <primitive object={group} />;
}
