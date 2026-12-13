import { useMemo } from "react";
import { RoundedBox, Instances, Instance } from "@react-three/drei";
import * as THREE from "three";
import { V3, mergeSolid, tubeGeo } from "./rw_kit.js";

export default function PottedBonsaiPine() {
  const { trunkGeo, leafGeo, leafInstances } = useMemo(() => {
    const trunkCurve = [
      V3(0, 0.2, 0),
      V3(-0.08, 0.42, 0.04),
      V3(0.06, 0.72, -0.02),
      V3(-0.05, 1.02, 0.03),
      V3(0.02, 1.3, 0),
    ];
    const branches = [
      tubeGeo(trunkCurve, 26, 0.052, 12),
      tubeGeo([V3(0, 0.22, 0), V3(0.16, 0.19, 0.1)], 8, 0.032, 8),
      tubeGeo([V3(0, 0.22, 0), V3(-0.15, 0.19, -0.08)], 8, 0.03, 8),
      tubeGeo([V3(-0.04, 0.44, 0.02), V3(0.24, 0.4, 0.12), V3(0.42, 0.36, 0.16)], 12, 0.026, 8),
      tubeGeo([V3(0.04, 0.68, -0.02), V3(-0.24, 0.74, 0.08), V3(-0.42, 0.7, 0.14)], 12, 0.025, 8),
      tubeGeo([V3(0.05, 0.86, -0.02), V3(0.32, 0.9, -0.1), V3(0.48, 0.84, -0.14)], 12, 0.024, 8),
      tubeGeo([V3(-0.04, 1.04, 0.03), V3(-0.28, 1.12, -0.1), V3(-0.4, 1.08, -0.14)], 10, 0.022, 8),
      tubeGeo([V3(0.01, 1.24, 0), V3(0.2, 1.34, 0.1), V3(0.32, 1.32, 0.12)], 10, 0.02, 8),
    ];

    const pads = [
      [0.36, 0.37, 0.14, 10],
      [-0.36, 0.71, 0.12, 12],
      [0.42, 0.86, -0.12, 12],
      [-0.34, 1.09, -0.12, 11],
      [0.26, 1.32, 0.1, 10],
      [0.02, 1.32, 0.0, 14],
    ];
    const items: Array<{ pos: [number, number, number]; rot: [number, number, number]; scale: [number, number, number] }> = [];
    for (const [cx, cy, cz, cnt] of pads) {
      items.push({ pos: [cx, cy, cz], rot: [0.17, cy * 2.13, -0.14], scale: [0.105, 0.052, 0.088] });
      for (let i = 0; i < cnt; i += 1) {
        const a = i * 2.399963 + cy * 3.1;
        const r = 0.052 + ((i + 0.5) / cnt) * 0.082;
        const dy = ((i - cnt * 0.5) / cnt) * 0.064;
        items.push({
          pos: [cx + Math.cos(a) * r, cy + dy + (i % 3) * 0.004, cz + Math.sin(a) * r],
          rot: [0.31 + i * 0.47, a + 0.13 * i, -0.29 + i * 0.61],
          scale: [0.068 + (i % 3) * 0.009, 0.044 + (i % 4) * 0.006, 0.058 + (i % 2) * 0.011],
        });
      }
    }
    const leaf = new THREE.IcosahedronGeometry(1, 1);
    return { trunkGeo: mergeSolid(branches), leafGeo: leaf, leafInstances: items };
  }, []);

  return (
    <group name="potted_bonsai_root">
      <RoundedBox name="ceramic_bonsai_pot" args={[0.72, 0.22, 0.56]} radius={0.025} smoothness={3} position={[0, 0.11, 0]}>
        <meshPhysicalMaterial color="#1b1e22" roughness={0.22} metalness={0.08} clearcoat={0.85} clearcoatRoughness={0.14} />
      </RoundedBox>
      <RoundedBox name="pot_rim_lip" args={[0.76, 0.04, 0.6]} radius={0.012} smoothness={2} position={[0, 0.21, 0]}>
        <meshPhysicalMaterial color="#181b1f" roughness={0.2} metalness={0.08} clearcoat={0.88} clearcoatRoughness={0.12} />
      </RoundedBox>
      <mesh name="mossy_soil_mound" position={[0, 0.21, 0]} scale={[1.25, 0.26, 0.96]}>
        <sphereGeometry args={[0.26, 20, 14]} />
        <meshStandardMaterial color="#343b24" roughness={0.94} metalness={0.02} />
      </mesh>
      <mesh name="bonsai_gnarled_trunk" geometry={trunkGeo}>
        <meshStandardMaterial color="#6e5c4a" roughness={0.84} metalness={0.02} />
      </mesh>
      <Instances name="bonsai_foliage_leaves" geometry={leafGeo} limit={leafInstances.length}>
        <meshPhysicalMaterial color="#1f5425" roughness={0.34} metalness={0.02} clearcoat={0.48} clearcoatRoughness={0.28} />
        {leafInstances.map((it, idx) => (
          <Instance key={idx} position={it.pos} rotation={it.rot} scale={it.scale} />
        ))}
      </Instances>
    </group>
  );
}
