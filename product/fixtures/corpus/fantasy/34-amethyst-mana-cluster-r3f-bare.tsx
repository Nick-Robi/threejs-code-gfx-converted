import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "fantasy", "variant": "v34", "primary": "#4c1d95", "secondary": "#292b33", "accent": "#a855f7", "glow": "#c084fc", "physical": true, "scale": 1.06};

export default function BareR3fAsset314() {
  return <R3fCategoryAsset spec={SPEC} />;
}
