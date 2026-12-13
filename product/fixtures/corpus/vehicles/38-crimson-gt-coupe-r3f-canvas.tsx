import { Canvas } from "@react-three/fiber";
import { ContactShadows, Grid, OrbitControls } from "@react-three/drei";
import { R3fCategoryAsset } from "../lib/r3f_builders";

const SPEC = {"category": "vehicles", "variant": "c38", "primary": "#b82026", "secondary": "#22252b", "accent": "#d4d8df", "glow": "#fef08a", "physical": false, "scale": 0.94};

export default function CanvasR3fScene78() {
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
