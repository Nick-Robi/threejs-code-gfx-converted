import { Canvas } from "@react-three/fiber";
import { ContactShadows, Grid, OrbitControls } from "@react-three/drei";
import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "vehicles", "variant": "c36", "primary": "#475569", "secondary": "#1e293b", "accent": "#ea580c", "glow": "#fb923c", "physical": false, "scale": 1.0};

export default function CanvasR3fScene76() {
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
