import { useMemo } from "react";
import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "39_templar_crusader_cape_r3f_webgpu", "archetype": "knight", "seed": 739};
const PAL = {"tslPrimary": "patinaBronze", "tslSecondary": "marble", "tslAccent": "rust", "primary": "#b4bcc6", "secondary": "#3d2e26", "accent": "#b82828", "glow": "#fbbf24", "displaceAmp": 0.0};

export default function R3fWebGpuAsset39() {
  const group = useMemo(() => buildHumanoidScene(CFG, makeTslPalette(PAL)).children[0], []);
  return <primitive object={group} />;
}
