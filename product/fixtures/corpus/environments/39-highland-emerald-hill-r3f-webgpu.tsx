import { useMemo } from "react";
import { buildEnvironmentScene } from "../lib/builders_environments.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "39_highland_emerald_hill_r3f_webgpu", "archetype": "terrain", "seed": 859};
const PAL = {"tslPrimary": "wood", "tslSecondary": "bark", "tslAccent": "rust", "primary": "#4d6e3f", "secondary": "#54473a", "accent": "#7a8f52", "glow": "#bbf7d0", "displaceAmp": 0.0};

export default function R3fWebGpuAsset159() {
  const group = useMemo(() => buildEnvironmentScene(CFG, makeTslPalette(PAL)).children[0], []);
  return <primitive object={group} />;
}
