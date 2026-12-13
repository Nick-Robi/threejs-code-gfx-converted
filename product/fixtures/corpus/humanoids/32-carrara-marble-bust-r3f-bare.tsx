import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "humanoids", "variant": "v32", "primary": "#e8e3dc", "secondary": "#8c847a", "accent": "#b89640", "glow": "#fde68a", "physical": true, "scale": 0.9};

export default function BareR3fAsset32() {
  return <R3fCategoryAsset spec={SPEC} />;
}
