import { useMemo } from "react";
import { buildHumanoidScene } from "../lib/builders_humanoids.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "40_heavy_atlas_automaton_r3f_webgpu", "archetype": "robot", "seed": 740};
const PAL = {"tslPrimary": "ice", "tslSecondary": "karstRock", "tslAccent": "crystal", "primary": "#5b6978", "secondary": "#272e38", "accent": "#e58c1f", "glow": "#22d3ee", "displaceAmp": 0.016};

export default function R3fWebGpuAsset40() {
  const group = useMemo(() => buildHumanoidScene(CFG, makeTslPalette(PAL)).children[0], []);
  return <primitive object={group} />;
}
