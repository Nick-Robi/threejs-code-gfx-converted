import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "animals", "variant": "v33", "primary": "#2e783d", "secondary": "#1d4a28", "accent": "#d4b83b", "glow": "#a3e635", "physical": false, "scale": 0.98};

export default function BareR3fAsset233() {
  return <R3fCategoryAsset spec={SPEC} />;
}
