import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "environments", "variant": "v32", "primary": "#b86239", "secondary": "#783f25", "accent": "#d98b5b", "glow": "#fed7aa", "physical": true, "scale": 0.9};

export default function BareR3fAsset152() {
  return <R3fCategoryAsset spec={SPEC} />;
}
