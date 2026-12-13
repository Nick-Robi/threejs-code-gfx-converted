import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "humanoids", "variant": "v31", "primary": "#7c4d6b", "secondary": "#2f2736", "accent": "#f59e0b", "glow": "#a78bfa", "physical": false, "scale": 1.06};

export default function BareR3fAsset31() {
  return <R3fCategoryAsset spec={SPEC} />;
}
