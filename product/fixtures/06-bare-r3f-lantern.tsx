import { useMemo } from "react";
import * as THREE from "three";

export default function Lantern() {
  const strutAngles = useMemo(() => [0, Math.PI * 0.5, Math.PI, Math.PI * 1.5], []);
  const handleGeo = useMemo(
    () => new THREE.TorusGeometry(0.23, 0.018, 14, 32, Math.PI),
    [],
  );

  return (
    <group name="lantern_root" position={[0, 0, 0]}>
      <mesh name="lantern_base_plinth" position={[0, 0.06, 0]} castShadow receiveShadow>
        <cylinderGeometry args={[0.26, 0.31, 0.12, 8]} />
        <meshStandardMaterial color="#23262c" metalness={0.86} roughness={0.42} />
      </mesh>

      <mesh name="lantern_base_collar" position={[0, 0.14, 0]} castShadow>
        <cylinderGeometry args={[0.21, 0.25, 0.07, 16]} />
        <meshStandardMaterial color="#8f6b32" metalness={0.9} roughness={0.28} />
      </mesh>

      <mesh name="lantern_glass_chamber" position={[0, 0.44, 0]}>
        <cylinderGeometry args={[0.19, 0.16, 0.54, 24]} />
        <meshPhysicalMaterial
          color="#eef8ff"
          transmission={0.92}
          opacity={1}
          transparent
          ior={1.52}
          thickness={0.18}
          roughness={0.08}
          metalness={0.0}
          attenuationColor="#ffdca8"
          attenuationDistance={0.9}
        />
      </mesh>

      <mesh name="lantern_emissive_core" position={[0, 0.42, 0]}>
        <capsuleGeometry args={[0.045, 0.18, 12, 20]} />
        <meshStandardMaterial
          color="#fff4cc"
          emissive="#ff9c2a"
          emissiveIntensity={3.5}
          roughness={0.18}
          metalness={0.0}
        />
      </mesh>

      <mesh name="lantern_filament_ring" position={[0, 0.42, 0]} rotation={[Math.PI / 2, 0, 0]}>
        <torusGeometry args={[0.08, 0.012, 12, 28]} />
        <meshStandardMaterial
          color="#ffcf70"
          emissive="#ff7b00"
          emissiveIntensity={2.6}
          metalness={0.5}
          roughness={0.25}
        />
      </mesh>

      <mesh name="lantern_filament_post_left" position={[-0.08, 0.29, 0]}>
        <cylinderGeometry args={[0.008, 0.008, 0.28, 10]} />
        <meshStandardMaterial color="#8f6b32" metalness={0.9} roughness={0.28} />
      </mesh>

      <mesh name="lantern_filament_post_right" position={[0.08, 0.29, 0]}>
        <cylinderGeometry args={[0.008, 0.008, 0.28, 10]} />
        <meshStandardMaterial color="#8f6b32" metalness={0.9} roughness={0.28} />
      </mesh>

      <group name="lantern_cage_struts">
        {strutAngles.map((angle, idx) => (
          <mesh
            key={idx}
            name={`lantern_strut_${idx + 1}`}
            position={[Math.cos(angle) * 0.21, 0.44, Math.sin(angle) * 0.21]}
            castShadow
          >
            <cylinderGeometry args={[0.018, 0.02, 0.632, 10]} />
            <meshStandardMaterial color="#1f2329" metalness={0.88} roughness={0.36} />
          </mesh>
        ))}
      </group>

      <mesh name="lantern_crown_ring" position={[0, 0.72, 0]} castShadow>
        <cylinderGeometry args={[0.25, 0.22, 0.08, 8]} />
        <meshStandardMaterial color="#23262c" metalness={0.86} roughness={0.4} />
      </mesh>

      <mesh name="lantern_cap_cone" position={[0, 0.85, 0]} castShadow>
        <coneGeometry args={[0.24, 0.2, 8]} />
        <meshStandardMaterial color="#2a2e36" metalness={0.82} roughness={0.34} />
      </mesh>

      <mesh name="lantern_finial" position={[0, 0.99, 0]} castShadow>
        <cylinderGeometry args={[0.032, 0.055, 0.09, 14]} />
        <meshStandardMaterial color="#9c7538" metalness={0.92} roughness={0.24} />
      </mesh>

      <mesh name="lantern_bail_handle" geometry={handleGeo} position={[0, 0.74, 0]} scale={[1, 1.38, 1]}>
        <meshStandardMaterial color="#8f6b32" metalness={0.9} roughness={0.3} />
      </mesh>
    </group>
  );
}
