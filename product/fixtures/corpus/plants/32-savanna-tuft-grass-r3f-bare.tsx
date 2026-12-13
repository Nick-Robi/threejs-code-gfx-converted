import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "plants", "variant": "v32", "primary": "#85993b", "secondary": "#4f4030", "accent": "#ca8a04", "glow": "#fef08a", "physical": true, "scale": 0.9};

export default function BareR3fAsset112() {
  return <R3fCategoryAsset spec={SPEC} />;
}
