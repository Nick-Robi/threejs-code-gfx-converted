import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "animals", "variant": "v31", "primary": "#46633d", "secondary": "#5e6e4a", "accent": "#9c8d62", "glow": "#34d399", "physical": false, "scale": 1.06};

export default function BareR3fAsset231() {
  return <R3fCategoryAsset spec={SPEC} />;
}
