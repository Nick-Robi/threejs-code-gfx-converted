import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "vehicles", "variant": "v32", "primary": "#1f5438", "secondary": "#1c1f24", "accent": "#c92b24", "glow": "#fde047", "physical": true, "scale": 0.9};

export default function BareR3fAsset72() {
  return <R3fCategoryAsset spec={SPEC} />;
}
