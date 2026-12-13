import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "machinery", "variant": "v30", "primary": "#b88a32", "secondary": "#38342e", "accent": "#d4aa4c", "glow": "#fde047", "physical": true, "scale": 0.98};

export default function BareR3fAsset270() {
  return <R3fCategoryAsset spec={SPEC} />;
}
