import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "plants", "variant": "v33", "primary": "#d96690", "secondary": "#2f6b3a", "accent": "#f59e0b", "glow": "#fef08a", "physical": false, "scale": 0.98};

export default function BareR3fAsset113() {
  return <R3fCategoryAsset spec={SPEC} />;
}
