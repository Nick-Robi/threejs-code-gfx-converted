import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "fantasy", "variant": "v31", "primary": "#2563eb", "secondary": "#5c422c", "accent": "#cbd5e1", "glow": "#38bdf8", "physical": false, "scale": 1.06};

export default function BareR3fAsset311() {
  return <R3fCategoryAsset spec={SPEC} />;
}
