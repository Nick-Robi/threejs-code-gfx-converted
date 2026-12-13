import { useMemo } from "react";
import { Instances, Instance } from "@react-three/drei";
import * as THREE from "three";
import { V3, latheGeo, mergeSolid, tubeGeo } from "./rw_kit.js";

function createBarredFeatherTexture(): THREE.CanvasTexture {
  const c = document.createElement("canvas");
  c.width = 256;
  c.height = 256;
  const ctx = c.getContext("2d");
  if (ctx) {
    ctx.fillStyle = "#8a7054";
    ctx.fillRect(0, 0, 256, 256);
    for (let y = 0; y < 256; y += 14) {
      ctx.fillStyle = y % 28 === 0 ? "#3c2c1e" : "#5e4632";
      for (let x = 0; x < 256; x += 28) {
        const off = (y % 28 === 0 ? 0 : 14);
        ctx.fillRect(x + off, y, 22, 6);
      }
    }
  }
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.wrapS = THREE.RepeatWrapping;
  tex.wrapT = THREE.RepeatWrapping;
  tex.repeat.set(3, 3);
  tex.needsUpdate = true;
  return tex;
}

export default function GreatHornedOwl() {
  const { bodyGeo, wingLGeo, wingRGeo, tailGeo, yuccaLeaves, featherTex } = useMemo(() => {
    const body = latheGeo(
      [[0.01, 0], [0.16, 0.08], [0.24, 0.32], [0.23, 0.62], [0.17, 0.82], [0.12, 0.92], [0.01, 0.96]],
      28,
    ).scale(0.95, 1, 1.05);
    const makeWing = (s: number) =>
      new THREE.SphereGeometry(0.22, 18, 14)
        .scale(0.36, 1.48, 0.92)
        .rotateZ(-s * 0.14)
        .rotateX(0.14)
        .translate(s * 0.21, 0.64, -0.04);
    const tail = new THREE.ConeGeometry(0.14, 0.38, 12).rotateX(Math.PI + 0.32).translate(0, 0.32, -0.2);

    const leaves: Array<{ pos: [number, number, number]; rot: [number, number, number]; scale: [number, number, number] }> = [];
    for (let ring = 0; ring < 2; ring += 1) {
      const cnt = ring === 0 ? 12 : 10;
      for (let i = 0; i < cnt; i += 1) {
        const a = (i / cnt) * Math.PI * 2 + ring * 0.25;
        const pitch = ring === 0 ? 0.85 : 0.48;
        leaves.push({
          pos: [Math.cos(a) * 0.18, 0.18 + ring * 0.08, Math.sin(a) * 0.18],
          rot: [Math.cos(a) * pitch, a, -Math.sin(a) * pitch],
          scale: [0.036, 0.56 - ring * 0.08, 0.014],
        });
      }
    }
    const trunkBase = tubeGeo([V3(0, 0, 0), V3(0, 0.24, 0)], 6, 0.14, 12);
    return {
      bodyGeo: mergeSolid([body.translate(0, 0.28, 0)]),
      wingLGeo: makeWing(-1),
      wingRGeo: makeWing(1),
      tailGeo: mergeSolid([tail, trunkBase.translate(0, -100, 0)]).center ? tail : tail,
      yuccaLeaves: leaves,
      featherTex: createBarredFeatherTexture(),
    };
  }, []);

  return (
    <group name="joshua_tree_great_horned_owl_root">
      <mesh name="joshua_tree_stem" position={[0, 0.16, 0]}>
        <cylinderGeometry args={[0.16, 0.2, 0.32, 16]} />
        <meshStandardMaterial color="#594a38" roughness={0.94} metalness={0.02} />
      </mesh>
      <Instances name="joshua_yucca_blades" limit={yuccaLeaves.length}>
        <coneGeometry args={[1, 1, 5]} />
        <meshStandardMaterial color="#4e5c30" roughness={0.78} metalness={0.02} />
        {yuccaLeaves.map((lf, idx) => (
          <Instance key={idx} position={lf.pos} rotation={lf.rot} scale={lf.scale} />
        ))}
      </Instances>

      <mesh name="owl_barred_torso" geometry={bodyGeo}>
        <meshStandardMaterial map={featherTex} roughness={0.86} metalness={0.02} />
      </mesh>
      <mesh name="owl_wing_left" geometry={wingLGeo}>
        <meshStandardMaterial color="#4a3828" roughness={0.86} metalness={0.02} />
      </mesh>
      <mesh name="owl_wing_right" geometry={wingRGeo}>
        <meshStandardMaterial color="#4a3828" roughness={0.86} metalness={0.02} />
      </mesh>
      <mesh name="owl_tail_feathers" geometry={tailGeo}>
        <meshStandardMaterial color="#3e2e20" roughness={0.88} metalness={0.02} />
      </mesh>

      <group name="owl_head_group" position={[0, 1.18, 0.02]} rotation={[0, -0.35, 0]}>
        <mesh name="owl_cranium">
          <sphereGeometry args={[0.18, 22, 16]} />
          <meshStandardMaterial map={featherTex} roughness={0.84} metalness={0.02} />
        </mesh>
        <mesh name="owl_facial_disc" position={[0, -0.01, 0.125]} scale={[0.98, 0.88, 0.38]}>
          <sphereGeometry args={[0.145, 18, 14]} />
          <meshStandardMaterial color="#9e7f5c" roughness={0.88} metalness={0.01} />
        </mesh>
        <mesh name="owl_hooked_beak" position={[0, -0.03, 0.19]} rotation={[Math.PI * 0.58, 0, 0]}>
          <coneGeometry args={[0.038, 0.11, 10]} />
          <meshStandardMaterial color="#24201c" roughness={0.38} metalness={0.14} />
        </mesh>
        {([-1, 1] as const).map((s) => (
          <group key={s}>
            <mesh name={`owl_eye_iris_${s > 0 ? "r" : "l"}`} position={[s * 0.068, 0.03, 0.14]}>
              <sphereGeometry args={[0.038, 14, 12]} />
              <meshPhysicalMaterial color="#e69e18" roughness={0.08} metalness={0.05} clearcoat={0.95} clearcoatRoughness={0.05} />
            </mesh>
            <mesh name={`owl_pupil_${s > 0 ? "r" : "l"}`} position={[s * 0.068, 0.03, 0.172]}>
              <sphereGeometry args={[0.018, 10, 8]} />
              <meshStandardMaterial color="#0b0b0c" roughness={0.1} metalness={0.0} />
            </mesh>
            <mesh name={`owl_ear_tuft_${s > 0 ? "r" : "l"}`} position={[s * 0.11, 0.18, -0.02]} rotation={[-0.24, 0, -s * 0.34]}>
              <coneGeometry args={[0.038, 0.18, 8]} />
              <meshStandardMaterial color="#3b2b1d" roughness={0.88} metalness={0.02} />
            </mesh>
          </group>
        ))}
      </group>
    </group>
  );
}
