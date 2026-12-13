import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "humanoids", "variant": "v30", "primary": "#4d6b8a", "secondary": "#2c3645", "accent": "#d97706", "glow": "#34d399", "physical": true, "scale": 0.98};

export default function BareR3fAsset30() {
  return <R3fCategoryAsset spec={SPEC} />;
}
