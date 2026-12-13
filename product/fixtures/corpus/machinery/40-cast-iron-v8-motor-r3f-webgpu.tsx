import { useMemo } from "react";
import { buildMachineryScene } from "../lib/builders_machinery.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "40_cast_iron_v8_motor_r3f_webgpu", "archetype": "engine", "seed": 980};
const PAL = {"tslPrimary": "lava", "tslSecondary": "concrete", "tslAccent": "crystal", "primary": "#525b66", "secondary": "#272c33", "accent": "#b86b28", "glow": "#fb923c", "displaceAmp": 0.014};

export default function R3fWebGpuAsset280() {
  const group = useMemo(() => buildMachineryScene(CFG, makeTslPalette(PAL)).children[0], []);
  return <primitive object={group} />;
}
