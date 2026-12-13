import { useMemo } from "react";
import { RoundedBox, Instances, Instance } from "@react-three/drei";
import * as THREE from "three";
import { V3, cylGeo, latheGeo, mergeSolid, tubeGeo } from "./rw_kit.js";

function createDialFaceTexture(): THREE.CanvasTexture {
  const c = document.createElement("canvas");
  c.width = 128;
  c.height = 128;
  const ctx = c.getContext("2d");
  if (ctx) {
    ctx.fillStyle = "#f4f1e6";
    ctx.fillRect(0, 0, 128, 128);
    ctx.strokeStyle = "#1c1e22";
    ctx.lineWidth = 4;
    ctx.beginPath();
    ctx.arc(64, 64, 54, 0, Math.PI * 2);
    ctx.stroke();
    for (let i = 0; i < 12; i += 1) {
      const a = (i / 12) * Math.PI * 2;
      ctx.beginPath();
      ctx.moveTo(64 + Math.cos(a) * 40, 64 + Math.sin(a) * 40);
      ctx.lineTo(64 + Math.cos(a) * 50, 64 + Math.sin(a) * 50);
      ctx.stroke();
    }
    ctx.strokeStyle = "#b82020";
    ctx.lineWidth = 3;
    ctx.beginPath();
    ctx.moveTo(64, 64);
    ctx.lineTo(96, 36);
    ctx.stroke();
  }
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.needsUpdate = true;
  return tex;
}

export default function StalSteamTurbine() {
  const { hullGeo, valveColsGeo, wheelLeftGeo, wheelRightGeo, copperPipesGeo, dialTex, gaugePos } = useMemo(() => {
    const body = latheGeo(
      [
        [0.01, -1.62], [0.24, -1.56], [0.28, -1.2], [0.36, -0.92], [0.36, -0.52],
        [0.44, -0.32], [0.46, 0.0], [0.44, 0.32], [0.36, 0.52], [0.36, 1.05],
        [0.32, 1.38], [0.22, 1.56], [0.01, 1.62],
      ],
      32,
    ).rotateZ(Math.PI * 0.5).translate(0, 0.68, 0);
    const flanges = [-1.18, -0.5, 0.5, 1.15].map((x) =>
      cylGeo(0.42, 0.42, 0.06, 26, [x, 0.68, 0], [0, 0, Math.PI * 0.5]),
    );
    const feet = [-1.1, 0, 1.1].map((x) => cylGeo(0.18, 0.24, 0.38, 16, [x, 0.19, 0]));
    const valves = mergeSolid([
      cylGeo(0.12, 0.13, 0.44, 18, [-0.16, 0.22, 0.56]),
      cylGeo(0.08, 0.09, 0.52, 16, [-0.16, 0.66, 0.56]),
      cylGeo(0.13, 0.14, 0.48, 18, [0.16, 0.24, 0.62]),
      cylGeo(0.085, 0.095, 0.56, 16, [0.16, 0.7, 0.62]),
      cylGeo(0.07, 0.07, 0.42, 12, [-0.16, 0.42, 0.36], [Math.PI * 0.5, 0, 0]),
      cylGeo(0.075, 0.075, 0.46, 12, [0.16, 0.44, 0.4], [Math.PI * 0.5, 0, 0]),
    ]);
    const mkHandwheel = (cx: number, cy: number, cz: number, r: number, tr: number) =>
      mergeSolid([
        new THREE.TorusGeometry(r, tr, 10, 24).rotateX(Math.PI * 0.5).translate(cx, cy, cz),
        cylGeo(tr * 1.4, tr * 1.4, 0.1, 10, [cx, cy - 0.04, cz]),
        cylGeo(tr * 0.7, tr * 0.7, r * 2, 8, [cx, cy, cz], [0, 0, Math.PI * 0.5]),
        cylGeo(tr * 0.7, tr * 0.7, r * 2, 8, [cx, cy, cz], [Math.PI * 0.5, 0, 0]),
      ]);
    const pipes = mergeSolid([
      tubeGeo([V3(0.24, 0.28, 0.56), V3(0.56, 0.28, 0.48), V3(0.74, 0.52, 0.44)], 14, 0.014, 8),
      tubeGeo([V3(0.24, 0.22, 0.56), V3(0.62, 0.22, 0.46), V3(0.82, 0.52, 0.44)], 14, 0.014, 8),
      tubeGeo([V3(-0.22, 0.26, 0.52), V3(-0.98, 0.26, 0.42), V3(-1.26, 0.46, 0.22)], 14, 0.016, 8),
    ]);
    const gp: Array<[number, number, number]> = [
      [0.64, 0.94, 0.465], [0.76, 0.94, 0.465], [0.88, 0.94, 0.465],
      [0.58, 0.82, 0.465], [0.7, 0.82, 0.465], [0.82, 0.82, 0.465], [0.94, 0.82, 0.465],
      [0.64, 0.7, 0.465], [0.76, 0.7, 0.465], [0.88, 0.7, 0.465],
    ];
    return {
      hullGeo: mergeSolid([body, ...flanges, ...feet]),
      valveColsGeo: valves,
      wheelLeftGeo: mkHandwheel(-0.16, 0.92, 0.56, 0.13, 0.016),
      wheelRightGeo: mkHandwheel(0.16, 0.98, 0.62, 0.16, 0.02),
      copperPipesGeo: pipes,
      dialTex: createDialFaceTexture(),
      gaugePos: gp,
    };
  }, []);

  return (
    <group name="stal_double_rotation_turbine_root">
      <mesh name="turbine_cast_iron_casing" geometry={hullGeo}>
        <meshPhysicalMaterial color="#181c22" roughness={0.28} metalness={0.78} clearcoat={0.58} clearcoatRoughness={0.22} />
      </mesh>
      <mesh name="foreground_throttle_valves" geometry={valveColsGeo}>
        <meshPhysicalMaterial color="#1d2128" roughness={0.34} metalness={0.72} clearcoat={0.4} clearcoatRoughness={0.28} />
      </mesh>
      <mesh name="valve_handwheel_left" geometry={wheelLeftGeo}>
        <meshStandardMaterial color="#b8c0c8" roughness={0.22} metalness={0.92} />
      </mesh>
      <mesh name="valve_handwheel_right" geometry={wheelRightGeo}>
        <meshStandardMaterial color="#c49e3a" roughness={0.24} metalness={0.9} />
      </mesh>

      <RoundedBox name="instrument_gauge_panel" args={[0.5, 0.42, 0.1]} radius={0.015} position={[0.76, 0.82, 0.41]}>
        <meshStandardMaterial color="#1a1e24" roughness={0.36} metalness={0.74} />
      </RoundedBox>
      <RoundedBox name="stal_brass_nameplate" args={[0.22, 0.11, 0.04]} radius={0.008} position={[0.76, 0.56, 0.42]}>
        <meshStandardMaterial color="#c69d38" roughness={0.28} metalness={0.88} />
      </RoundedBox>

      <Instances name="brass_gauge_bezels" limit={gaugePos.length}>
        <cylinderGeometry args={[0.052, 0.052, 0.036, 18]} />
        <meshStandardMaterial color="#cca43e" roughness={0.22} metalness={0.9} />
        {gaugePos.map((p, idx) => (
          <Instance key={idx} position={p} rotation={[Math.PI / 2, 0, 0]} />
        ))}
      </Instances>
      <Instances name="gauge_white_dials" limit={gaugePos.length}>
        <cylinderGeometry args={[0.044, 0.044, 0.022, 18]} />
        <meshStandardMaterial map={dialTex} roughness={0.2} metalness={0.05} />
        {gaugePos.map((p, idx) => (
          <Instance key={idx} position={[p[0], p[1], p[2] + 0.013]} rotation={[Math.PI / 2, 0, 0]} />
        ))}
      </Instances>

      <mesh name="copper_lubrication_lines" geometry={copperPipesGeo}>
        <meshPhysicalMaterial color="#b86538" roughness={0.24} metalness={0.92} clearcoat={0.45} clearcoatRoughness={0.2} />
      </mesh>
    </group>
  );
}
