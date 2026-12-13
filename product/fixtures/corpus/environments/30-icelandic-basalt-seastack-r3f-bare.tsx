import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "environments", "variant": "v30", "primary": "#42632b", "secondary": "#262a2e", "accent": "#5b646c", "glow": "#94a3b8", "physical": true, "scale": 0.98};

export default function BareR3fAsset150() {
  return <R3fCategoryAsset spec={SPEC} />;
}
