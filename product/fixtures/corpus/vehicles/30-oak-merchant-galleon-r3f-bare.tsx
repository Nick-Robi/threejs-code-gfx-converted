import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "vehicles", "variant": "v30", "primary": "#6b4426", "secondary": "#38261a", "accent": "#d8ccb2", "glow": "#fbbf24", "physical": true, "scale": 0.98};

export default function BareR3fAsset70() {
  return <R3fCategoryAsset spec={SPEC} />;
}
