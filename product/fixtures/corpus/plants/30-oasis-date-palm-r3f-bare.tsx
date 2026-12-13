import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "plants", "variant": "v30", "primary": "#4c8738", "secondary": "#785f46", "accent": "#8c562b", "glow": "#bef264", "physical": true, "scale": 0.98};

export default function BareR3fAsset110() {
  return <R3fCategoryAsset spec={SPEC} />;
}
