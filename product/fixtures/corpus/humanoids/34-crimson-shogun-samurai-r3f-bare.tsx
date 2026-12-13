import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "humanoids", "variant": "v34", "primary": "#8f1d24", "secondary": "#1d1f24", "accent": "#d4a63a", "glow": "#facc15", "physical": true, "scale": 1.06};

export default function BareR3fAsset34() {
  return <R3fCategoryAsset spec={SPEC} />;
}
