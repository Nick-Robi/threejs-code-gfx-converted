import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "vehicles", "variant": "v31", "primary": "#523828", "secondary": "#24272c", "accent": "#9e332c", "glow": "#fde68a", "physical": false, "scale": 1.06};

export default function BareR3fAsset71() {
  return <R3fCategoryAsset spec={SPEC} />;
}
