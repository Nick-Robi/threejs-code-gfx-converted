import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "humanoids", "variant": "v29", "primary": "#d96b27", "secondary": "#2b3038", "accent": "#e2b243", "glow": "#7dd3fc", "physical": false, "scale": 0.9};

export default function BareR3fAsset29() {
  return <R3fCategoryAsset spec={SPEC} />;
}
