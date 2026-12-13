import { Canvas } from "@react-three/fiber";
import { ContactShadows, Grid, OrbitControls } from "@react-three/drei";
import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "environments", "variant": "c35", "primary": "#9c5938", "secondary": "#613a27", "accent": "#c78654", "glow": "#fde68a", "physical": true, "scale": 0.94};

export default function CanvasR3fScene155() {
  return (
    <Canvas shadows camera={{ position: [2.6, 1.9, 3.0], fov: 42 }}>
      <ambientLight intensity={0.5} />
      <directionalLight position={[4, 6, 4]} intensity={2.1} />
      <R3fCategoryAsset spec={SPEC} />
      <ContactShadows position={[0, 0.001, 0]} opacity={0.4} scale={10} blur={2} />
      <Grid args={[12, 12]} />
      <OrbitControls />
    </Canvas>
  );
}
