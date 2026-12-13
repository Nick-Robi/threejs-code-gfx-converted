import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "fantasy", "variant": "v32", "primary": "#6b4426", "secondary": "#2e241c", "accent": "#b88a32", "glow": "#fde047", "physical": true, "scale": 0.9};

export default function BareR3fAsset312() {
  return <R3fCategoryAsset spec={SPEC} />;
}
