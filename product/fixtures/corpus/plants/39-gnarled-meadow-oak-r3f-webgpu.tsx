import { useMemo } from "react";
import { buildPlantScene } from "../lib/builders_plants.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "39_gnarled_meadow_oak_r3f_webgpu", "archetype": "tree", "seed": 819};
const PAL = {"tslPrimary": "rust", "tslSecondary": "concrete", "tslAccent": "patinaBronze", "primary": "#3a6e32", "secondary": "#4d3826", "accent": "#7cb342", "glow": "#bef264", "displaceAmp": 0.0};

export default function R3fWebGpuAsset119() {
  const group = useMemo(() => buildPlantScene(CFG, makeTslPalette(PAL)).children[0], []);
  return <primitive object={group} />;
}
