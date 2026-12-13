import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "plants", "variant": "v34", "primary": "#eab308", "secondary": "#2d6435", "accent": "#4a2e1b", "glow": "#fde047", "physical": true, "scale": 1.06};

export default function BareR3fAsset114() {
  return <R3fCategoryAsset spec={SPEC} />;
}
