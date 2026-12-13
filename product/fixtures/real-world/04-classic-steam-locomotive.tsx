import { useMemo } from "react";
import { RoundedBox, Instances, Instance } from "@react-three/drei";
import * as THREE from "three";
import { V3, boxGeo, cylGeo, extrudePoly, latheGeo, mergeSolid, tubeGeo } from "./rw_kit.js";

function createNumberPlateTexture(): THREE.CanvasTexture {
  const c = document.createElement("canvas");
  c.width = 256;
  c.height = 96;
  const ctx = c.getContext("2d");
  if (ctx) {
    ctx.fillStyle = "#141618";
    ctx.fillRect(0, 0, 256, 96);
    ctx.strokeStyle = "#d4ad42";
    ctx.lineWidth = 6;
    ctx.strokeRect(6, 6, 244, 84);
    ctx.fillStyle = "#e5c158";
    ctx.font = "bold 54px serif";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText("92220", 128, 50);
  }
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.needsUpdate = true;
  return tex;
}

export default function ClassicSteamLocomotive() {
  const { smokeboxDoor, deflectors, drawHook, plateTex, stackGeo } = useMemo(() => {
    const door = latheGeo([[0.01, 0.14], [0.36, 0.12], [0.46, 0.05], [0.48, 0]], 32).rotateX(Math.PI * 0.5);
    const defL = extrudePoly([[0, 0], [0.75, 0], [0.75, 0.92], [0.16, 0.98], [0, 0.8]], 0.024, 0.005, 1)
      .rotateY(Math.PI * 0.5).translate(-0.56, 0.66, 0.72);
    const defR = extrudePoly([[0, 0], [0.75, 0], [0.75, 0.92], [0.16, 0.98], [0, 0.8]], 0.024, 0.005, 1)
      .rotateY(Math.PI * 0.5).translate(0.54, 0.66, 0.72);
    const defBr = [
      boxGeo(0.16, 0.03, 0.04, [-0.48, 1.18, 0.98]),
      boxGeo(0.16, 0.03, 0.04, [0.48, 1.18, 0.98]),
      boxGeo(0.16, 0.03, 0.04, [-0.48, 1.18, 1.32]),
      boxGeo(0.16, 0.03, 0.04, [0.48, 1.18, 1.32]),
    ];
    const hook = mergeSolid([
      tubeGeo([V3(0, 0.42, 1.54), V3(0, 0.42, 1.66), V3(0, 0.34, 1.69), V3(0, 0.31, 1.6)], 14, 0.024, 8),
      tubeGeo([V3(-0.18, 0.42, 1.54), V3(-0.24, 0.24, 1.64), V3(-0.2, 0.14, 1.52)], 12, 0.02, 8),
    ]);
    const stack = mergeSolid([
      cylGeo(0.11, 0.12, 0.26, 20, [0, 1.58, 1.04]),
      new THREE.TorusGeometry(0.12, 0.024, 10, 22).rotateX(Math.PI * 0.5).translate(0, 1.71, 1.04),
      boxGeo(0.03, 0.14, 0.03, [0, 1.24, 1.52]),
      boxGeo(0.28, 0.024, 0.024, [0, 1.18, 1.54]),
    ]);
    return {
      smokeboxDoor: door,
      deflectors: mergeSolid([defL, defR, ...defBr]),
      drawHook: hook,
      plateTex: createNumberPlateTexture(),
      stackGeo: stack,
    };
  }, []);

  return (
    <group name="evening_star_92220_locomotive_root">
      <mesh name="smokebox_and_boiler" position={[0, 1.14, 0.24]} rotation={[Math.PI / 2, 0, 0]}>
        <cylinderGeometry args={[0.48, 0.5, 2.38, 32]} />
        <meshPhysicalMaterial color="#181b1f" roughness={0.28} metalness={0.72} clearcoat={0.55} clearcoatRoughness={0.24} />
      </mesh>
      <mesh name="smokebox_door_dome" geometry={smokeboxDoor} position={[0, 1.14, 1.43]}>
        <meshPhysicalMaterial color="#15181c" roughness={0.24} metalness={0.76} clearcoat={0.62} clearcoatRoughness={0.2} />
      </mesh>
      <mesh name="smoke_deflectors" geometry={deflectors}>
        <meshPhysicalMaterial color="#181b20" roughness={0.3} metalness={0.7} clearcoat={0.45} clearcoatRoughness={0.25} />
      </mesh>
      <mesh name="chimney_and_dart" geometry={stackGeo}>
        <meshStandardMaterial color="#1e2228" roughness={0.34} metalness={0.82} />
      </mesh>

      <mesh name="numberplate_92220" position={[0, 1.32, 1.52]}>
        <boxGeometry args={[0.32, 0.11, 0.06]} />
        <meshStandardMaterial map={plateTex} roughness={0.32} metalness={0.68} />
      </mesh>

      <RoundedBox name="brunswick_green_cab" args={[1.14, 1.04, 0.86]} radius={0.03} position={[0, 1.16, -1.16]}>
        <meshPhysicalMaterial color="#1b4d32" roughness={0.32} metalness={0.35} clearcoat={0.55} clearcoatRoughness={0.22} />
      </RoundedBox>
      <RoundedBox name="running_plate_chassis" args={[1.18, 0.14, 2.95]} radius={0.02} position={[0, 0.62, 0.04]}>
        <meshStandardMaterial color="#1e4d33" roughness={0.38} metalness={0.42} />
      </RoundedBox>

      <RoundedBox name="crimson_bufferbeam" args={[1.22, 0.3, 0.16]} radius={0.015} position={[0, 0.44, 1.46]}>
        <meshPhysicalMaterial color="#cc2222" roughness={0.28} metalness={0.22} clearcoat={0.6} clearcoatRoughness={0.2} />
      </RoundedBox>
      <Instances name="bufferbeam_rivets" limit={10}>
        <sphereGeometry args={[0.016, 8, 6]} />
        <meshStandardMaterial color="#d8302c" roughness={0.32} metalness={0.38} />
        {[-0.46, -0.32, -0.18, -0.06, 0.06, 0.18, 0.32, 0.46, -0.32, 0.32].map((x, idx) => (
          <Instance key={idx} position={[x, idx < 8 ? 0.5 : 0.37, 1.535]} />
        ))}
      </Instances>
      {([-0.42, 0.42] as const).map((x) => (
        <group key={x} name={`front_buffer_${x > 0 ? "r" : "l"}`} position={[x, 0.44, 1.56]}>
          <mesh rotation={[Math.PI / 2, 0, 0]}>
            <cylinderGeometry args={[0.08, 0.1, 0.18, 18]} />
            <meshStandardMaterial color="#c42020" roughness={0.32} metalness={0.35} />
          </mesh>
          <mesh position={[0, 0, 0.095]} rotation={[Math.PI / 2, 0, 0]}>
            <cylinderGeometry args={[0.135, 0.135, 0.036, 22]} />
            <meshStandardMaterial color="#9fa4aa" roughness={0.38} metalness={0.86} />
          </mesh>
        </group>
      ))}
      <mesh name="drawbar_hook_and_hose" geometry={drawHook}>
        <meshStandardMaterial color="#7d848c" roughness={0.44} metalness={0.82} />
      </mesh>

      <Instances name="driving_wheels" limit={8}>
        <cylinderGeometry args={[0.28, 0.28, 0.07, 22]} />
        <meshStandardMaterial color="#23382c" roughness={0.4} metalness={0.74} />
        {[-0.56, 0.56].flatMap((x) =>
          [-0.95, -0.25, 0.42, 1.04].map((z, k) => (
            <Instance key={`${x}_${k}`} position={[x, 0.28, z]} rotation={[0, 0, Math.PI / 2]} />
          )),
        )}
      </Instances>
      {([-0.6, 0.6] as const).map((x) => (
        <mesh key={x} name={`coupling_rod_${x > 0 ? "r" : "l"}`} position={[x, 0.28, 0.04]}>
          <boxGeometry args={[0.03, 0.055, 2.04]} />
          <meshStandardMaterial color="#b4bcc4" roughness={0.28} metalness={0.9} />
        </mesh>
      ))}
    </group>
  );
}
