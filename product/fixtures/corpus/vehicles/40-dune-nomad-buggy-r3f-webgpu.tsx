import { useMemo } from "react";
import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "40_dune_nomad_buggy_r3f_webgpu", "archetype": "buggy", "seed": 780};
const PAL = {"tslPrimary": "runic", "tslSecondary": "concrete", "tslAccent": "patinaBronze", "primary": "#b87936", "secondary": "#2c2824", "accent": "#9ca3af", "glow": "#fbbf24", "displaceAmp": 0.0};

export default function R3fWebGpuAsset80() {
  const group = useMemo(() => buildVehicleScene(CFG, makeTslPalette(PAL)).children[0], []);
  return <primitive object={group} />;
}
