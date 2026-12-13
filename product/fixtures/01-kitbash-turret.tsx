import { useMemo } from "react";
import { Canvas } from "@react-three/fiber";
import * as THREE from "three";

function createTurretMarkingsTexture(): THREE.CanvasTexture {
  const canvas = document.createElement("canvas");
  canvas.width = 512;
  canvas.height = 512;
  const ctx = canvas.getContext("2d");
  if (ctx) {
    ctx.fillStyle = "#2d3540";
    ctx.fillRect(0, 0, 512, 512);
    ctx.fillStyle = "#d99b1e";
    for (let i = -512; i < 1024; i += 48) {
      ctx.beginPath();
      ctx.moveTo(i, 420);
      ctx.lineTo(i + 24, 420);
      ctx.lineTo(i + 74, 512);
      ctx.lineTo(i + 50, 512);
      ctx.closePath();
      ctx.fill();
    }
    ctx.strokeStyle = "#5c6878";
    ctx.lineWidth = 6;
    ctx.strokeRect(18, 18, 476, 380);
    ctx.fillStyle = "#e8eef5";
    ctx.font = "bold 46px monospace";
    ctx.fillText("T2A-01", 42, 92);
    ctx.fillStyle = "#59b5ff";
    ctx.fillRect(42, 118, 148, 14);
  }
  const tex = new THREE.CanvasTexture(canvas);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.wrapS = THREE.RepeatWrapping;
  tex.wrapT = THREE.RepeatWrapping;
  tex.repeat.set(2, 2);
  tex.offset.set(0.125, 0.25);
  tex.needsUpdate = true;
  return tex;
}

function createPanelBumpTexture(): THREE.CanvasTexture {
  const canvas = document.createElement("canvas");
  canvas.width = 256;
  canvas.height = 256;
  const ctx = canvas.getContext("2d");
  if (ctx) {
    ctx.fillStyle = "#808080";
    ctx.fillRect(0, 0, 256, 256);
    ctx.strokeStyle = "#303030";
    ctx.lineWidth = 4;
    ctx.strokeRect(12, 12, 232, 232);
    ctx.fillStyle = "#d8d8d8";
    for (const [x, y] of [
      [26, 26],
      [230, 26],
      [26, 230],
      [230, 230],
    ] as const) {
      ctx.beginPath();
      ctx.arc(x, y, 7, 0, Math.PI * 2);
      ctx.fill();
    }
  }
  const tex = new THREE.CanvasTexture(canvas);
  tex.wrapS = THREE.RepeatWrapping;
  tex.wrapT = THREE.RepeatWrapping;
  tex.repeat.set(2, 2);
  tex.needsUpdate = true;
  return tex;
}

function buildLatheCollarGeometry(): THREE.LatheGeometry {
  const profile = [
    new THREE.Vector2(0.42, 0.0),
    new THREE.Vector2(0.56, 0.06),
    new THREE.Vector2(0.54, 0.22),
    new THREE.Vector2(0.46, 0.34),
    new THREE.Vector2(0.36, 0.42),
    new THREE.Vector2(0.32, 0.46),
  ];
  return new THREE.LatheGeometry(profile, 32);
}

function buildExtrudedWingGeometry(): THREE.ExtrudeGeometry {
  const shape = new THREE.Shape();
  shape.moveTo(0, 0);
  shape.lineTo(0.48, 0.08);
  shape.lineTo(0.56, 0.34);
  shape.lineTo(0.24, 0.46);
  shape.lineTo(0, 0.36);
  shape.closePath();
  return new THREE.ExtrudeGeometry(shape, {
    depth: 0.09,
    bevelEnabled: true,
    bevelSegments: 2,
    steps: 1,
    bevelSize: 0.015,
    bevelThickness: 0.015,
  });
}

export function KitbashTurretAssembly() {
  const { markingsMap, bumpMap, collarGeo, wingGeo } = useMemo(
    () => ({
      markingsMap: createTurretMarkingsTexture(),
      bumpMap: createPanelBumpTexture(),
      collarGeo: buildLatheCollarGeometry(),
      wingGeo: buildExtrudedWingGeometry(),
    }),
    [],
  );

  return (
    <group name="turret_root" position={[0, 0, 0]}>
      <group name="pedestal_pivot" position={[0, 0, 0]}>
        <mesh name="pedestal_base" position={[0, 0.14, 0]} castShadow receiveShadow>
          <cylinderGeometry args={[0.58, 0.68, 0.28, 24]} />
          <meshStandardMaterial color="#3c4450" metalness={0.78} roughness={0.38} />
        </mesh>
        <mesh name="armored_collar" geometry={collarGeo} position={[0, 0.28, 0]} castShadow>
          <meshPhysicalMaterial
            color="#4a586b"
            metalness={0.65}
            roughness={0.28}
            clearcoat={0.85}
            clearcoatRoughness={0.14}
            bumpMap={bumpMap}
            bumpScale={0.015}
          />
        </mesh>
      </group>

      <group name="yaw_ring_pivot" position={[0, 0.74, 0]} rotation={[0, 0.35, 0]}>
        <mesh name="turret_hull" position={[0, 0.22, 0]} castShadow receiveShadow>
          <boxGeometry args={[0.76, 0.44, 0.92]} />
          <meshPhysicalMaterial
            map={markingsMap}
            bumpMap={bumpMap}
            bumpScale={0.012}
            metalness={0.55}
            roughness={0.32}
            clearcoat={0.9}
            clearcoatRoughness={0.12}
          />
        </mesh>

        <mesh name="sensor_optics" position={[0, 0.48, 0.28]}>
          <cylinderGeometry args={[0.09, 0.11, 0.14, 20]} />
          <meshStandardMaterial
            color="#0e1a26"
            emissive="#25b8ff"
            emissiveIntensity={2.2}
            metalness={0.4}
            roughness={0.15}
          />
        </mesh>

        <group name="wing_left" position={[0.38, 0.04, -0.05]}>
          <mesh name="wing_left_plate" geometry={wingGeo} castShadow>
            <meshPhysicalMaterial
              color="#334154"
              metalness={0.72}
              roughness={0.26}
              clearcoat={0.75}
              clearcoatRoughness={0.18}
            />
          </mesh>
        </group>

        <group name="wing_right_mirrored" position={[-0.38, 0.04, -0.05]} scale={[-1, 1, 1]}>
          <mesh name="wing_right_plate" geometry={wingGeo} castShadow>
            <meshPhysicalMaterial
              color="#334154"
              metalness={0.72}
              roughness={0.26}
              clearcoat={0.75}
              clearcoatRoughness={0.18}
            />
          </mesh>
        </group>

        <group name="elevation_cradle_pivot" position={[0, 0.24, 0.42]} rotation={[-0.18, 0, 0]}>
          <group name="twin_barrel_assembly">
            <mesh name="barrel_left" position={[0.16, 0, 0.48]} rotation={[Math.PI / 2, 0, 0]}>
              <cylinderGeometry args={[0.055, 0.07, 0.96, 20]} />
              <meshStandardMaterial color="#1f252d" metalness={0.9} roughness={0.24} />
            </mesh>
            <mesh name="barrel_right" position={[-0.16, 0, 0.48]} rotation={[Math.PI / 2, 0, 0]}>
              <cylinderGeometry args={[0.055, 0.07, 0.96, 20]} />
              <meshStandardMaterial color="#1f252d" metalness={0.9} roughness={0.24} />
            </mesh>
            <mesh name="muzzle_brake_left" position={[0.16, 0, 0.98]} rotation={[Math.PI / 2, 0, 0]}>
              <cylinderGeometry args={[0.078, 0.068, 0.14, 16]} />
              <meshStandardMaterial color="#c97b1e" metalness={0.6} roughness={0.35} />
            </mesh>
            <mesh name="muzzle_brake_right" position={[-0.16, 0, 0.98]} rotation={[Math.PI / 2, 0, 0]}>
              <cylinderGeometry args={[0.078, 0.068, 0.14, 16]} />
              <meshStandardMaterial color="#c97b1e" metalness={0.6} roughness={0.35} />
            </mesh>
          </group>
        </group>
      </group>
    </group>
  );
}

export default function KitbashTurretScene() {
  return (
    <Canvas shadows camera={{ position: [2.8, 2.0, 3.2], fov: 42 }}>
      <ambientLight intensity={0.45} />
      <directionalLight position={[4, 6, 4]} intensity={2.2} castShadow />
      <KitbashTurretAssembly />
      <mesh name="studio_floor" rotation={[-Math.PI / 2, 0, 0]} position={[0, 0, 0]} receiveShadow>
        <planeGeometry args={[40, 40]} />
        <meshStandardMaterial color="#1b1f27" roughness={0.92} metalness={0.0} />
      </mesh>
      <mesh name="studio_shadow_catcher" rotation={[-Math.PI / 2, 0, 0]} position={[0, 0.002, 0]}>
        <planeGeometry args={[24, 24]} />
        <shadowMaterial opacity={0.35} />
      </mesh>
      <gridHelper args={[20, 20]} />
    </Canvas>
  );
}
