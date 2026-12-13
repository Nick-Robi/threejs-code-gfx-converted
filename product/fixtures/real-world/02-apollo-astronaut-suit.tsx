import { useMemo } from "react";
import { RoundedBox } from "@react-three/drei";
import * as THREE from "three";
import { V3, latheGeo, mergeSolid, tubeGeo } from "./rw_kit.js";

function createSuitPatchTexture(): THREE.CanvasTexture {
  const c = document.createElement("canvas");
  c.width = 256;
  c.height = 160;
  const ctx = c.getContext("2d");
  if (ctx) {
    ctx.fillStyle = "#f2f3f5";
    ctx.fillRect(0, 0, 256, 160);
    ctx.fillStyle = "#b9282c";
    for (let i = 0; i < 7; i += 1) ctx.fillRect(0, i * 24, 256, 12);
    ctx.fillStyle = "#20396e";
    ctx.fillRect(0, 0, 108, 84);
    ctx.fillStyle = "#ffffff";
    for (let r = 0; r < 4; r += 1) {
      for (let k = 0; k < 5; k += 1) {
        ctx.beginPath();
        ctx.arc(14 + k * 20, 12 + r * 20, 3.2, 0, Math.PI * 2);
        ctx.fill();
      }
    }
  }
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.needsUpdate = true;
  return tex;
}

export default function ApolloAstronautSuit() {
  const { suitTorso, armLeft, armRight, legLeft, legRight, visorGeo, lunarBase, flagTex } = useMemo(() => {
    const torso = latheGeo(
      [[0.01, 0], [0.22, 0.04], [0.25, 0.24], [0.27, 0.48], [0.24, 0.66], [0.16, 0.74]],
      28,
    ).scale(1.06, 1.0, 0.88);
    const armL = mergeSolid([
      new THREE.SphereGeometry(0.105, 16, 12).translate(-0.25, 1.37, 0),
      tubeGeo([V3(-0.25, 1.37, 0), V3(-0.36, 1.12, 0.04), V3(-0.34, 0.84, 0.08)], 18, 0.092, 14),
    ]);
    const armR = mergeSolid([
      new THREE.SphereGeometry(0.105, 16, 12).translate(0.25, 1.37, 0),
      tubeGeo([V3(0.25, 1.37, 0), V3(0.37, 1.15, 0.08), V3(0.22, 1.04, 0.26)], 18, 0.092, 14),
    ]);
    const legL = tubeGeo([V3(-0.14, 0.82, 0), V3(-0.17, 0.46, 0.02), V3(-0.18, 0.14, 0)], 18, 0.112, 14);
    const legR = tubeGeo([V3(0.14, 0.82, 0), V3(0.18, 0.46, -0.01), V3(0.22, 0.14, -0.02)], 18, 0.112, 14);
    const visor = new THREE.SphereGeometry(0.214, 32, 22, Math.PI * 0.14, Math.PI * 0.72, Math.PI * 0.2, Math.PI * 0.56);
    const base = new THREE.CylinderGeometry(0.56, 0.62, 0.08, 28);
    const bp = base.getAttribute("position");
    for (let i = 0; i < bp.count; i += 1) {
      if (bp.getY(i) > 0) bp.setY(i, bp.getY(i) + Math.sin(bp.getX(i) * 7.5 + bp.getZ(i) * 6.5) * 0.014);
    }
    base.computeVertexNormals();
    return {
      suitTorso: mergeSolid([torso.translate(0, 0.78, 0)]),
      armLeft: armL,
      armRight: armR,
      legLeft: legL,
      legRight: legR,
      visorGeo: visor,
      lunarBase: base,
      flagTex: createSuitPatchTexture(),
    };
  }, []);

  return (
    <group name="apollo_a7l_astronaut_root">
      <mesh name="lunar_regolith_pad" geometry={lunarBase} position={[0, 0.04, 0]}>
        <meshStandardMaterial color="#6e6d69" roughness={0.94} metalness={0.02} />
      </mesh>
      <mesh name="a7l_pressure_torso" geometry={suitTorso}>
        <meshPhysicalMaterial color="#e6e6e2" roughness={0.76} metalness={0.02} sheen={0.35} sheenColor="#ffffff" sheenRoughness={0.85} />
      </mesh>
      <mesh name="a7l_arm_left" geometry={armLeft}>
        <meshStandardMaterial color="#e3e3de" roughness={0.78} metalness={0.02} />
      </mesh>
      <mesh name="a7l_arm_right" geometry={armRight}>
        <meshStandardMaterial color="#e3e3de" roughness={0.78} metalness={0.02} />
      </mesh>
      <mesh name="a7l_leg_left" geometry={legLeft}>
        <meshStandardMaterial color="#deded8" roughness={0.8} metalness={0.02} />
      </mesh>
      <mesh name="a7l_leg_right" geometry={legRight}>
        <meshStandardMaterial color="#deded8" roughness={0.8} metalness={0.02} />
      </mesh>

      <RoundedBox name="plss_life_support_backpack" args={[0.46, 0.68, 0.24]} radius={0.04} smoothness={3} position={[0, 1.38, -0.26]}>
        <meshStandardMaterial color="#ecece8" roughness={0.62} metalness={0.06} />
      </RoundedBox>
      <RoundedBox name="ops_top_module" args={[0.42, 0.16, 0.22]} radius={0.025} smoothness={2} position={[0, 1.78, -0.25]}>
        <meshStandardMaterial color="#d8d9d6" roughness={0.58} metalness={0.1} />
      </RoundedBox>
      <RoundedBox name="chest_rcu_box" args={[0.24, 0.22, 0.13]} radius={0.02} smoothness={2} position={[0, 1.24, 0.25]}>
        <meshStandardMaterial color="#dcdcd6" roughness={0.52} metalness={0.14} />
      </RoundedBox>

      <mesh name="umbilical_port_blue" position={[-0.08, 1.07, 0.25]} rotation={[Math.PI / 2, 0, 0]}>
        <cylinderGeometry args={[0.032, 0.036, 0.06, 16]} />
        <meshStandardMaterial color="#245496" roughness={0.34} metalness={0.78} />
      </mesh>
      <mesh name="umbilical_port_red" position={[-0.04, 0.99, 0.24]} rotation={[Math.PI / 2, 0, 0]}>
        <cylinderGeometry args={[0.032, 0.036, 0.06, 16]} />
        <meshStandardMaterial color="#a62426" roughness={0.34} metalness={0.78} />
      </mesh>
      <mesh name="umbilical_port_red_r" position={[0.06, 0.97, 0.21]} rotation={[Math.PI / 2, 0, 0]}>
        <cylinderGeometry args={[0.026, 0.028, 0.08, 16]} />
        <meshStandardMaterial color="#b02828" roughness={0.34} metalness={0.76} />
      </mesh>

      <mesh name="shoulder_us_flag_patch" position={[0.4, 1.29, 0.06]} rotation={[0.04, 1.32, -0.18]}>
        <boxGeometry args={[0.11, 0.068, 0.016]} />
        <meshStandardMaterial map={flagTex} roughness={0.78} metalness={0.0} />
      </mesh>

      <mesh name="helmet_bubble_shell" position={[0, 1.66, 0.02]}>
        <sphereGeometry args={[0.205, 28, 22]} />
        <meshStandardMaterial color="#ebebea" roughness={0.48} metalness={0.05} />
      </mesh>
      <mesh name="helmet_gold_visor" geometry={visorGeo} position={[0, 1.66, 0.022]}>
        <meshPhysicalMaterial color="#c49b3c" roughness={0.07} metalness={0.95} clearcoat={0.95} clearcoatRoughness={0.06} />
      </mesh>
      <mesh name="helmet_neck_ring" position={[0, 1.48, 0.01]} rotation={[Math.PI / 2, 0, 0]}>
        <torusGeometry args={[0.17, 0.026, 12, 28]} />
        <meshStandardMaterial color="#6e7680" roughness={0.34} metalness={0.82} />
      </mesh>

      <mesh name="glove_left" position={[-0.34, 0.82, 0.08]}>
        <sphereGeometry args={[0.098, 16, 12]} />
        <meshStandardMaterial color="#9a9894" roughness={0.82} metalness={0.04} />
      </mesh>
      <mesh name="glove_right" position={[0.19, 1.03, 0.29]}>
        <sphereGeometry args={[0.098, 16, 12]} />
        <meshStandardMaterial color="#9a9894" roughness={0.82} metalness={0.04} />
      </mesh>
      <RoundedBox name="lunar_boot_left" args={[0.17, 0.12, 0.29]} radius={0.03} position={[-0.18, 0.11, 0.05]}>
        <meshStandardMaterial color="#585652" roughness={0.88} metalness={0.08} />
      </RoundedBox>
      <RoundedBox name="lunar_boot_right" args={[0.17, 0.12, 0.29]} radius={0.03} position={[0.22, 0.11, 0.04]}>
        <meshStandardMaterial color="#585652" roughness={0.88} metalness={0.08} />
      </RoundedBox>
    </group>
  );
}
