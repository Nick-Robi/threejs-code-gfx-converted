import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "vehicles", "variant": "v33", "primary": "#2c3138", "secondary": "#1a1c20", "accent": "#b8822e", "glow": "#fb923c", "physical": false, "scale": 0.98};

export default function BareR3fAsset73() {
  return <R3fCategoryAsset spec={SPEC} />;
}
