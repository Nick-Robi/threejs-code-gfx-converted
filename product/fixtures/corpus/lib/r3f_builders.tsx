import { useMemo } from "react";
import { RoundedBox, Instances, Instance, Center } from "@react-three/drei";
import * as THREE from "three";

export interface R3fAssetSpec {
  category: string;
  variant: string;
  primary: string;
  secondary: string;
  accent: string;
  glow?: string;
  physical?: boolean;
  scale?: number;
}

function Mat({
  color,
  roughness = 0.4,
  metalness = 0.3,
  emissive,
  emissiveIntensity = 0,
  physical = false,
  transmission = 0,
}: {
  color: string;
  roughness?: number;
  metalness?: number;
  emissive?: string;
  emissiveIntensity?: number;
  physical?: boolean;
  transmission?: number;
}) {
  if (physical || transmission > 0) {
    return (
      <meshPhysicalMaterial
        color={color}
        roughness={roughness}
        metalness={metalness}
        clearcoat={transmission > 0 ? 0.85 : 0.45}
        clearcoatRoughness={0.18}
        transmission={transmission}
        ior={1.5}
        thickness={0.18}
        transparent={transmission > 0}
        emissive={emissive ?? "#000000"}
        emissiveIntensity={emissiveIntensity}
      />
    );
  }
  return (
    <meshStandardMaterial
      color={color}
      roughness={roughness}
      metalness={metalness}
      emissive={emissive ?? "#000000"}
      emissiveIntensity={emissiveIntensity}
    />
  );
}

export function R3fCategoryAsset({ spec }: { spec: R3fAssetSpec }) {
  const sc = spec.scale ?? 1.0;
  const latheArch = useMemo(() => {
    const pts = [
      new THREE.Vector2(0.01, 0),
      new THREE.Vector2(0.26, 0.04),
      new THREE.Vector2(0.32, 0.24),
      new THREE.Vector2(0.2, 0.56),
      new THREE.Vector2(0.14, 0.72),
      new THREE.Vector2(0.01, 0.76),
    ];
    return new THREE.LatheGeometry(pts, 24);
  }, []);

  if (spec.category === "humanoids") {
    return (
      <group name={`r3f_humanoid_${spec.variant}`} scale={[sc, sc, sc]}>
        <RoundedBox name="torso" args={[0.48, 0.58, 0.3]} radius={0.04} smoothness={3} position={[0, 1.08, 0]}>
          <Mat color={spec.primary} metalness={0.65} roughness={0.32} physical={spec.physical} />
        </RoundedBox>
        <mesh name="head" position={[0, 1.56, 0]}>
          <sphereGeometry args={[0.16, 20, 16]} />
          <Mat color={spec.primary} metalness={0.68} roughness={0.28} physical={spec.physical} />
        </mesh>
        <mesh name="visor" position={[0, 1.58, 0.13]}>
          <boxGeometry args={[0.2, 0.05, 0.05]} />
          <Mat color={spec.glow ?? "#38bdf8"} emissive={spec.glow ?? "#38bdf8"} emissiveIntensity={2.2} roughness={0.15} metalness={0.1} />
        </mesh>
        {([-1, 1] as const).map((s) => (
          <group key={s} name={s < 0 ? "limb_left_mirrored" : "limb_right"} scale={s < 0 ? [-1, 1, 1] : [1, 1, 1]}>
            <mesh name="pauldron" position={[0.32, 1.3, 0]}>
              <sphereGeometry args={[0.11, 14, 12]} />
              <Mat color={spec.accent} metalness={0.78} roughness={0.26} physical={spec.physical} />
            </mesh>
            <mesh name="arm" position={[0.34, 0.96, 0.04]} rotation={[-0.18, 0, -0.1]}>
              <capsuleGeometry args={[0.06, 0.42, 8, 14]} />
              <Mat color={spec.secondary} metalness={0.5} roughness={0.44} />
            </mesh>
            <mesh name="leg" position={[0.14, 0.42, 0]}>
              <capsuleGeometry args={[0.08, 0.56, 8, 14]} />
              <Mat color={spec.primary} metalness={0.6} roughness={0.36} />
            </mesh>
            <RoundedBox name="boot" args={[0.14, 0.09, 0.24]} radius={0.02} position={[0.14, 0.045, 0.05]}>
              <Mat color={spec.secondary} metalness={0.45} roughness={0.5} />
            </RoundedBox>
          </group>
        ))}
      </group>
    );
  }

  if (spec.category === "vehicles") {
    return (
      <group name={`r3f_vehicle_${spec.variant}`} scale={[sc, sc, sc]}>
        <RoundedBox name="chassis" args={[0.96, 0.36, 2.24]} radius={0.06} smoothness={3} position={[0, 0.42, 0]}>
          <Mat color={spec.primary} metalness={0.58} roughness={0.28} physical={spec.physical} />
        </RoundedBox>
        <RoundedBox name="cabin" args={[0.78, 0.34, 1.06]} radius={0.06} smoothness={3} position={[0, 0.72, -0.14]}>
          <Mat color="#d8f0ff" roughness={0.08} metalness={0.0} transmission={0.84} />
        </RoundedBox>
        <mesh name="spoiler" position={[0, 0.76, -1.04]} rotation={[0.16, 0, 0]}>
          <boxGeometry args={[1.02, 0.04, 0.22]} />
          <Mat color={spec.accent} metalness={0.72} roughness={0.28} />
        </mesh>
        <Instances name="wheels_instanced" limit={4}>
          <cylinderGeometry args={[0.25, 0.25, 0.16, 20]} />
          <meshStandardMaterial color={spec.secondary} roughness={0.72} metalness={0.18} />
          <Instance position={[-0.54, 0.25, 0.72]} rotation={[0, 0, Math.PI / 2]} />
          <Instance position={[0.54, 0.25, 0.72]} rotation={[0, 0, Math.PI / 2]} />
          <Instance position={[-0.54, 0.25, -0.72]} rotation={[0, 0, Math.PI / 2]} />
          <Instance position={[0.54, 0.25, -0.72]} rotation={[0, 0, Math.PI / 2]} />
        </Instances>
      </group>
    );
  }

  if (spec.category === "plants") {
    return (
      <group name={`r3f_plant_${spec.variant}`} scale={[sc, sc, sc]}>
        <mesh name="planter_pot" position={[0, 0.18, 0]}>
          <cylinderGeometry args={[0.3, 0.22, 0.36, 18]} />
          <Mat color={spec.accent} roughness={0.74} metalness={0.05} />
        </mesh>
        <mesh name="trunk" position={[0, 0.72, 0]}>
          <cylinderGeometry args={[0.065, 0.11, 0.86, 12]} />
          <Mat color={spec.secondary} roughness={0.86} metalness={0.02} />
        </mesh>
        <Instances name="foliage_clusters" limit={7}>
          <icosahedronGeometry args={[0.28, 1]} />
          <meshStandardMaterial color={spec.primary} roughness={0.62} metalness={0.02} />
          <Instance position={[0, 1.38, 0]} scale={[1.2, 0.95, 1.2]} />
          <Instance position={[0.34, 1.18, 0.12]} scale={[0.9, 0.8, 0.9]} />
          <Instance position={[-0.32, 1.22, -0.14]} scale={[0.95, 0.82, 0.95]} />
          <Instance position={[0.1, 1.14, -0.34]} scale={[0.85, 0.76, 0.85]} />
          <Instance position={[-0.12, 1.16, 0.34]} scale={[0.82, 0.74, 0.82]} />
          <Instance position={[0.24, 1.46, -0.16]} scale={[0.72, 0.68, 0.72]} />
          <Instance position={[-0.22, 1.48, 0.18]} scale={[0.7, 0.65, 0.7]} />
        </Instances>
      </group>
    );
  }

  if (spec.category === "environments") {
    return (
      <group name={`r3f_env_${spec.variant}`} scale={[sc, sc, sc]}>
        <mesh name="cliff_slab" position={[0, 0.24, 0]}>
          <cylinderGeometry args={[1.1, 1.28, 0.48, 9]} />
          <Mat color={spec.secondary} roughness={0.88} metalness={0.04} />
        </mesh>
        <mesh name="primary_crag" position={[-0.22, 0.86, -0.14]} rotation={[0.08, 0.5, 0.05]}>
          <dodecahedronGeometry args={[0.62, 1]} />
          <Mat color={spec.primary} roughness={0.84} metalness={0.05} />
        </mesh>
        <mesh name="secondary_rock" position={[0.56, 0.62, 0.24]} rotation={[-0.12, 1.2, 0.1]}>
          <dodecahedronGeometry args={[0.38, 1]} />
          <Mat color={spec.accent} roughness={0.82} metalness={0.04} />
        </mesh>
        <mesh name="tide_pool" position={[0.28, 0.49, -0.22]}>
          <cylinderGeometry args={[0.36, 0.36, 0.04, 18]} />
          <Mat color="#60c8e8" roughness={0.08} metalness={0.0} transmission={0.82} />
        </mesh>
      </group>
    );
  }

  if (spec.category === "buildings") {
    return (
      <group name={`r3f_building_${spec.variant}`} scale={[sc, sc, sc]}>
        <RoundedBox name="plinth" args={[1.44, 0.22, 1.44]} radius={0.02} position={[0, 0.11, 0]}>
          <Mat color={spec.secondary} roughness={0.78} metalness={0.06} />
        </RoundedBox>
        <RoundedBox name="lower_story" args={[1.18, 0.92, 1.18]} radius={0.02} position={[0, 0.68, 0]}>
          <Mat color={spec.primary} roughness={0.68} metalness={0.08} physical={spec.physical} />
        </RoundedBox>
        <RoundedBox name="upper_story" args={[0.88, 0.72, 0.88]} radius={0.02} position={[0, 1.5, 0]}>
          <Mat color={spec.primary} roughness={0.62} metalness={0.1} />
        </RoundedBox>
        <mesh name="pitched_roof" position={[0, 2.16, 0]} rotation={[0, Math.PI / 4, 0]}>
          <coneGeometry args={[0.78, 0.64, 4]} />
          <Mat color={spec.accent} roughness={0.55} metalness={0.22} />
        </mesh>
        <mesh name="beacon_window" position={[0, 1.52, 0.45]}>
          <boxGeometry args={[0.32, 0.34, 0.04]} />
          <Mat color={spec.glow ?? "#ffd278"} emissive={spec.glow ?? "#ffaa33"} emissiveIntensity={1.8} roughness={0.18} metalness={0.05} />
        </mesh>
      </group>
    );
  }

  if (spec.category === "animals") {
    return (
      <Center top>
        <group name={`r3f_animal_${spec.variant}`} scale={[sc, sc, sc]}>
          <mesh name="animal_torso" position={[0, 0.56, 0]} rotation={[Math.PI / 2, 0, 0]}>
            <capsuleGeometry args={[0.22, 0.56, 10, 18]} />
            <Mat color={spec.primary} roughness={0.58} metalness={0.04} physical={spec.physical} />
          </mesh>
          <mesh name="animal_head" position={[0, 0.82, 0.48]}>
            <sphereGeometry args={[0.16, 16, 14]} />
            <Mat color={spec.primary} roughness={0.54} metalness={0.04} />
          </mesh>
          <mesh name="animal_snout" position={[0, 0.78, 0.62]} rotation={[Math.PI / 2, 0, 0]}>
            <cylinderGeometry args={[0.05, 0.08, 0.14, 12]} />
            <Mat color={spec.secondary} roughness={0.62} metalness={0.04} />
          </mesh>
          {([-1, 1] as const).map((s) => (
            <group key={s} name={`animal_side_${s > 0 ? "r" : "l"}`}>
              <mesh name="ear" position={[s * 0.1, 0.98, 0.44]} rotation={[0, 0, -s * 0.25]}>
                <coneGeometry args={[0.05, 0.14, 8]} />
                <Mat color={spec.accent} roughness={0.6} metalness={0.04} />
              </mesh>
              <mesh name="front_leg" position={[s * 0.15, 0.26, 0.26]}>
                <capsuleGeometry args={[0.055, 0.36, 8, 12]} />
                <Mat color={spec.secondary} roughness={0.64} metalness={0.04} />
              </mesh>
              <mesh name="rear_leg" position={[s * 0.15, 0.26, -0.26]}>
                <capsuleGeometry args={[0.058, 0.36, 8, 12]} />
                <Mat color={spec.secondary} roughness={0.64} metalness={0.04} />
              </mesh>
            </group>
          ))}
        </group>
      </Center>
    );
  }

  if (spec.category === "machinery") {
    return (
      <group name={`r3f_machinery_${spec.variant}`} scale={[sc, sc, sc]}>
        <RoundedBox name="machine_bed" args={[1.36, 0.22, 0.84]} radius={0.03} position={[0, 0.11, 0]}>
          <Mat color={spec.secondary} metalness={0.78} roughness={0.38} />
        </RoundedBox>
        <mesh name="boiler_drum" position={[0, 0.56, 0]} rotation={[0, 0, Math.PI / 2]}>
          <cylinderGeometry args={[0.28, 0.28, 1.02, 24]} />
          <Mat color={spec.primary} metalness={0.82} roughness={0.28} physical={spec.physical} />
        </mesh>
        <mesh name="flywheel_rim" position={[0.64, 0.56, 0]} rotation={[0, Math.PI / 2, 0]}>
          <torusGeometry args={[0.38, 0.045, 12, 28]} />
          <Mat color={spec.accent} metalness={0.88} roughness={0.24} />
        </mesh>
        <mesh name="pressure_gauge" position={[-0.22, 0.94, 0]}>
          <cylinderGeometry args={[0.1, 0.1, 0.06, 18]} />
          <Mat color={spec.accent} metalness={0.86} roughness={0.22} />
        </mesh>
      </group>
    );
  }

  return (
    <group name={`r3f_fantasy_${spec.variant}`} scale={[sc, sc, sc]}>
      <mesh name="relic_base" geometry={latheArch} position={[0, 0, 0]}>
        <Mat color={spec.accent} metalness={0.86} roughness={0.24} physical={spec.physical} />
      </mesh>
      <mesh name="relic_halo" position={[0, 0.98, 0]} rotation={[0.35, 0.2, 0]}>
        <torusGeometry args={[0.38, 0.028, 12, 32]} />
        <Mat color={spec.primary} metalness={0.82} roughness={0.22} physical={spec.physical} />
      </mesh>
      <mesh name="relic_crystal" position={[0, 0.98, 0]}>
        <octahedronGeometry args={[0.2, 0]} />
        <Mat color={spec.glow ?? "#a855f7"} emissive={spec.glow ?? "#a855f7"} emissiveIntensity={2.4} roughness={0.12} metalness={0.1} physical />
      </mesh>
    </group>
  );
}
