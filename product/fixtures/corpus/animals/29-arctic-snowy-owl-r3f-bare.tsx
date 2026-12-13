import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "animals", "variant": "v29", "primary": "#e6e9ec", "secondary": "#7c848c", "accent": "#d9a036", "glow": "#fde047", "physical": false, "scale": 0.9};

export default function BareR3fAsset229() {
  return <R3fCategoryAsset spec={SPEC} />;
}
