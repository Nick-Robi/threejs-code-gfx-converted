import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "plants", "variant": "v31", "primary": "#2f6e33", "secondary": "#403126", "accent": "#65a30d", "glow": "#bef264", "physical": false, "scale": 1.06};

export default function BareR3fAsset111() {
  return <R3fCategoryAsset spec={SPEC} />;
}
