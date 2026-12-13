import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "vehicles", "variant": "v29", "primary": "#a82424", "secondary": "#242428", "accent": "#d6c7a1", "glow": "#fed7aa", "physical": false, "scale": 0.9};

export default function BareR3fAsset69() {
  return <R3fCategoryAsset spec={SPEC} />;
}
