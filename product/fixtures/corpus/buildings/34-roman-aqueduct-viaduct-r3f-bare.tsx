import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "buildings", "variant": "v34", "primary": "#b8ac98", "secondary": "#786f61", "accent": "#8c7f6b", "glow": "#fef3c7", "physical": true, "scale": 1.06};

export default function BareR3fAsset194() {
  return <R3fCategoryAsset spec={SPEC} />;
}
