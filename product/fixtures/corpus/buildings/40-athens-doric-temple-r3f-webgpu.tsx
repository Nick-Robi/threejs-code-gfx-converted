import { useMemo } from "react";
import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "40_athens_doric_temple_r3f_webgpu", "archetype": "temple", "seed": 900};
const PAL = {"tslPrimary": "bricks", "tslSecondary": "romanPaving", "tslAccent": "patinaBronze", "primary": "#dfd6c7", "secondary": "#a89d8a", "accent": "#c9b99b", "glow": "#fef3c7", "displaceAmp": 0.0};

export default function R3fWebGpuAsset200() {
  const group = useMemo(() => buildBuildingScene(CFG, makeTslPalette(PAL)).children[0], []);
  return <primitive object={group} />;
}
