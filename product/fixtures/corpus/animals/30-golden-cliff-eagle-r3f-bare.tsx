import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "animals", "variant": "v30", "primary": "#593e28", "secondary": "#2e2016", "accent": "#d49b2a", "glow": "#facc15", "physical": true, "scale": 0.98};

export default function BareR3fAsset230() {
  return <R3fCategoryAsset spec={SPEC} />;
}
