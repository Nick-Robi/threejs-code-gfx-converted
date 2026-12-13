import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "fantasy", "variant": "v33", "primary": "#4d2b3a", "secondary": "#261c22", "accent": "#d4a838", "glow": "#facc15", "physical": false, "scale": 0.98};

export default function BareR3fAsset313() {
  return <R3fCategoryAsset spec={SPEC} />;
}
