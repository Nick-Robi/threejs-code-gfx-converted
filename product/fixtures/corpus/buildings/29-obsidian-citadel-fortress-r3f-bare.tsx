import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "buildings", "variant": "v29", "primary": "#3a3e47", "secondary": "#22252b", "accent": "#7c2d12", "glow": "#f97316", "physical": false, "scale": 0.9};

export default function BareR3fAsset189() {
  return <R3fCategoryAsset spec={SPEC} />;
}
