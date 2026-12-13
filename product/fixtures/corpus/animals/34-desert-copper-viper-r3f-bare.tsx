import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "animals", "variant": "v34", "primary": "#9e5c34", "secondary": "#5c341f", "accent": "#d4a66a", "glow": "#fb923c", "physical": true, "scale": 1.06};

export default function BareR3fAsset234() {
  return <R3fCategoryAsset spec={SPEC} />;
}
