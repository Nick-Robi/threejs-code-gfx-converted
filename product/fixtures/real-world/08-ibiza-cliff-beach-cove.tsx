import { useMemo } from "react";
import { Instances, Instance } from "@react-three/drei";
import * as THREE from "three";
import { createNoise3D } from "simplex-noise";
import { mergeSolid } from "./rw_kit.js";

function makeRng(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function sculptRock(rad: number, det: number, seed: number, sx: number, sy: number, sz: number) {
  const n3 = createNoise3D(makeRng(seed));
  const g = new THREE.IcosahedronGeometry(rad, det);
  const p = g.getAttribute("position");
  for (let i = 0; i < p.count; i += 1) {
    const x = p.getX(i);
    const y = p.getY(i);
    const z = p.getZ(i);
    const f = 0.8 + 0.22 * n3(x * 1.8, y * 2.1, z * 1.8) + 0.1 * n3(x * 4.2, y * 4.2, z * 4.2);
    const flatTop = y > rad * 0.45 ? rad * 0.45 + (y - rad * 0.45) * 0.22 : y;
    const softBot = flatTop < -rad * 0.42 ? -rad * 0.42 + (flatTop + rad * 0.42) * 0.38 : flatTop;
    p.setXYZ(i, x * sx * f, softBot * sy * f, z * sz * f);
  }
  g.computeVertexNormals();
  return g;
}

export default function IbizaCliffBeachCove() {
  const { headlandGeo, seaStackGeo, isletGeo, seabedGeo } = useMemo(() => {
    const cliff = sculptRock(0.86, 3, 801, 1.02, 0.92, 1.18).translate(0.76, 0.56, 0.14);
    const stack = sculptRock(0.62, 3, 802, 1.12, 0.92, 0.95).translate(-0.28, 0.46, -0.18);
    const islet = sculptRock(0.32, 2, 803, 1.15, 0.85, 0.9).translate(-1.12, 0.26, -0.78);
    const bed = new THREE.BoxGeometry(3.2, 0.22, 2.6, 20, 2, 20);
    const bp = bed.getAttribute("position");
    for (let i = 0; i < bp.count; i += 1) {
      if (bp.getY(i) > 0) {
        const x = bp.getX(i);
        const z = bp.getZ(i);
        const slope = Math.max(0, (x + 0.4) * 0.16);
        bp.setY(i, bp.getY(i) + slope + Math.sin(x * 2.8 + z * 3.1) * 0.025);
      }
    }
    bed.computeVertexNormals();
    return {
      headlandGeo: cliff,
      seaStackGeo: stack,
      isletGeo: islet,
      seabedGeo: mergeSolid([bed.translate(0, 0.11, 0)]),
    };
  }, []);

  return (
    <group name="ibiza_pou_des_lleo_cove_root">
      <mesh name="pebble_seabed_beach" geometry={seabedGeo}>
        <meshStandardMaterial color="#c49464" roughness={0.92} metalness={0.02} />
      </mesh>
      <mesh name="terracotta_coastal_cliff" geometry={headlandGeo}>
        <meshStandardMaterial color="#a86238" roughness={0.9} metalness={0.03} />
      </mesh>
      <mesh name="offshore_ochre_seastack" geometry={seaStackGeo}>
        <meshStandardMaterial color="#965a34" roughness={0.88} metalness={0.03} />
      </mesh>
      <mesh name="distant_sea_islet" geometry={isletGeo}>
        <meshStandardMaterial color="#8f5d3c" roughness={0.88} metalness={0.03} />
      </mesh>
      <mesh name="turquoise_cove_water" position={[-0.36, 0.24, -0.18]}>
        <boxGeometry args={[2.35, 0.12, 2.46]} />
        <meshPhysicalMaterial
          color="#1e949c"
          roughness={0.08}
          metalness={0.0}
          transmission={0.78}
          ior={1.33}
          thickness={0.35}
          attenuationColor="#126872"
          attenuationDistance={0.9}
          transparent
        />
      </mesh>
      <Instances name="mediterranean_scrub_bushes" limit={8}>
        <icosahedronGeometry args={[0.16, 1]} />
        <meshStandardMaterial color="#4e5c36" roughness={0.86} metalness={0.02} />
        <Instance position={[0.78, 0.88, 0.26]} scale={[1.3, 0.72, 1.1]} />
        <Instance position={[1.02, 0.86, -0.08]} scale={[1.1, 0.65, 1.2]} />
        <Instance position={[0.58, 0.85, 0.56]} scale={[0.95, 0.6, 0.95]} />
        <Instance position={[1.06, 0.84, 0.44]} scale={[0.88, 0.58, 1.05]} />
        <Instance position={[0.68, 0.86, -0.28]} scale={[0.9, 0.62, 0.85]} />
        <Instance position={[0.86, 0.86, 0.62]} scale={[0.85, 0.55, 0.92]} />
        <Instance position={[-0.26, 0.72, -0.18]} scale={[0.72, 0.52, 0.72]} />
        <Instance position={[1.12, 0.82, -0.34]} scale={[0.78, 0.54, 0.8]} />
      </Instances>
    </group>
  );
}
