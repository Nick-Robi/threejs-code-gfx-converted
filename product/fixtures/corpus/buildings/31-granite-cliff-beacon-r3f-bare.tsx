import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "buildings", "variant": "v31", "primary": "#9e988c", "secondary": "#524f49", "accent": "#1d4ed8", "glow": "#fde047", "physical": false, "scale": 1.06};

export default function BareR3fAsset191() {
  return <R3fCategoryAsset spec={SPEC} />;
}
