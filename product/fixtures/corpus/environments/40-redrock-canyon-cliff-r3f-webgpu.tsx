import { useMemo } from "react";
import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "40_redrock_canyon_cliff_r3f_webgpu", "archetype": "cliff", "seed": 860};
const PAL = {"tslPrimary": "karstRock", "tslSecondary": "concrete", "tslAccent": "scales", "primary": "#a64f33", "secondary": "#6b3324", "accent": "#d18456", "glow": "#fed7aa", "displaceAmp": 0.015};

export default function R3fWebGpuAsset160() {
  const group = useMemo(() => buildEnvironmentScene(CFG, makeTslPalette(PAL)).children[0], []);
  return <primitive object={group} />;
}
