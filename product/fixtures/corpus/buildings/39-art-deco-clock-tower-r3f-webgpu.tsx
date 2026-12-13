import { useMemo } from "react";
import { buildBuildingScene } from "../lib/builders_buildings.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "39_art_deco_clock_tower_r3f_webgpu", "archetype": "tower", "seed": 899};
const PAL = {"tslPrimary": "scales", "tslSecondary": "roughClay", "tslAccent": "crystal", "primary": "#c9bda8", "secondary": "#575046", "accent": "#b88a34", "glow": "#fde047", "displaceAmp": 0.0};

export default function R3fWebGpuAsset199() {
  const group = useMemo(() => buildBuildingScene(CFG, makeTslPalette(PAL)).children[0], []);
  return <primitive object={group} />;
}
