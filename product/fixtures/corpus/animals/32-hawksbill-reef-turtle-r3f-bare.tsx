import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "animals", "variant": "v32", "primary": "#7a512d", "secondary": "#4a3e2e", "accent": "#c99646", "glow": "#2dd4bf", "physical": true, "scale": 0.9};

export default function BareR3fAsset232() {
  return <R3fCategoryAsset spec={SPEC} />;
}
