import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "fantasy", "variant": "v30", "primary": "#b8242e", "secondary": "#5c422c", "accent": "#c99636", "glow": "#f43f5e", "physical": true, "scale": 0.98};

export default function BareR3fAsset310() {
  return <R3fCategoryAsset spec={SPEC} />;
}
