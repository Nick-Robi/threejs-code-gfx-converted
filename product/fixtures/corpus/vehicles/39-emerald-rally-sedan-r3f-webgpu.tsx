import { useMemo } from "react";
import { buildVehicleScene } from "../lib/builders_vehicles.js";
import { makeTslPalette } from "../lib/tsl_textures.js";

const CFG = {"name": "39_emerald_rally_sedan_r3f_webgpu", "archetype": "car", "seed": 779};
const PAL = {"tslPrimary": "romanPaving", "tslSecondary": "bricks", "tslAccent": "wood", "primary": "#1f6f4a", "secondary": "#1f2428", "accent": "#e5a932", "glow": "#fef9c3", "displaceAmp": 0.0};

export default function R3fWebGpuAsset79() {
  const group = useMemo(() => buildVehicleScene(CFG, makeTslPalette(PAL)).children[0], []);
  return <primitive object={group} />;
}
