import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "humanoids", "variant": "v33", "primary": "#7d5c3b", "secondary": "#3a4542", "accent": "#2f7a68", "glow": "#99f6e4", "physical": false, "scale": 0.98};

export default function BareR3fAsset33() {
  return <R3fCategoryAsset spec={SPEC} />;
}
