import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "buildings", "variant": "v32", "primary": "#dcd4c4", "secondary": "#5c4a3d", "accent": "#3d2f28", "glow": "#fbbf24", "physical": true, "scale": 0.9};

export default function BareR3fAsset192() {
  return <R3fCategoryAsset spec={SPEC} />;
}
