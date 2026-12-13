import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "vehicles", "variant": "v34", "primary": "#d94f26", "secondary": "#27303c", "accent": "#e2e8f0", "glow": "#38bdf8", "physical": true, "scale": 1.06};

export default function BareR3fAsset74() {
  return <R3fCategoryAsset spec={SPEC} />;
}
