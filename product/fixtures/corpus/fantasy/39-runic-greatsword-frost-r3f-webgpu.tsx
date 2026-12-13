import { useMemo } from "react";
import { buildFantasyScene } from "../lib/builders_fantasy.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "39_runic_greatsword_frost_r3f_webgpu", "archetype": "sword", "seed": 1019};
const PAL = {"tslPrimary": "patinaBronze", "tslSecondary": "marble", "tslAccent": "rust", "primary": "#94a3b8", "secondary": "#2b2522", "accent": "#c89b3c", "glow": "#38bdf8", "displaceAmp": 0.0};

export default function R3fWebGpuAsset319() {
  const group = useMemo(() => buildFantasyScene(CFG, makeTslPalette(PAL)).children[0], []);
  return <primitive object={group} />;
}
