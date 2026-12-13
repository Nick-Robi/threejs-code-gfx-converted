import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "buildings", "variant": "v30", "primary": "#eaecef", "secondary": "#646a72", "accent": "#c42b2b", "glow": "#fef08a", "physical": true, "scale": 0.98};

export default function BareR3fAsset190() {
  return <R3fCategoryAsset spec={SPEC} />;
}
