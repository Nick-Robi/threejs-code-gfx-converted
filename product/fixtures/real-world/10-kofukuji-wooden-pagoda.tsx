import { useMemo } from "react";
import { RoundedBox } from "@react-three/drei";
import * as THREE from "three";
import { boxGeo, cylGeo, latheGeo, mergeSolid } from "./rw_kit.js";

function buildCurvedPagodaRoof(span: number, yBase: number): THREE.BufferGeometry {
  const parts: THREE.BufferGeometry[] = [];
  const layers = 4;
  for (let l = 0; l < layers; l += 1) {
    const t = l / (layers - 1);
    const w = span * (1.0 - t * 0.36);
    const y = yBase + t * 0.16;
    parts.push(boxGeo(w, 0.048, w, [0, y, 0]));
  }
  for (const sx of [-1, 1]) {
    for (const sz of [-1, 1]) {
      const diag = Math.atan2(sz, sx);
      parts.push(
        boxGeo(span * 0.42, 0.04, 0.065, [sx * span * 0.42, yBase + 0.05, sz * span * 0.42], [0, -diag, sx * 0.24]),
      );
    }
  }
  const brackets: THREE.BufferGeometry[] = [];
  const bw = span * 0.62;
  for (let k = -1; k <= 1; k += 1) {
    brackets.push(
      boxGeo(0.055, 0.09, 0.14, [k * bw * 0.34, yBase - 0.05, bw * 0.5]),
      boxGeo(0.055, 0.09, 0.14, [k * bw * 0.34, yBase - 0.05, -bw * 0.5]),
      boxGeo(0.14, 0.09, 0.055, [bw * 0.5, yBase - 0.05, k * bw * 0.34]),
      boxGeo(0.14, 0.09, 0.055, [-bw * 0.5, yBase - 0.05, k * bw * 0.34]),
    );
  }
  return mergeSolid([...parts, ...brackets]);
}

export default function KofukujiWoodenPagoda() {
  const { timberGeo, plasterGeo, roofsGeo, spireGeo, stoneStepsGeo } = useMemo(() => {
    const timber: THREE.BufferGeometry[] = [];
    const plaster: THREE.BufferGeometry[] = [];
    const roofs: THREE.BufferGeometry[] = [];
    let y = 0.24;
    for (let tier = 0; tier < 5; tier += 1) {
      const s = 1.0 - tier * 0.095;
      const coreW = 0.96 * s;
      const storyH = tier === 0 ? 0.54 : 0.34;
      plaster.push(boxGeo(coreW * 0.92, storyH + 0.02, coreW * 0.92, [0, y + storyH * 0.5 - 0.01, 0]));
      for (const sx of [-1, 1]) {
        for (const sz of [-1, 1]) {
          timber.push(cylGeo(0.036, 0.038, storyH + 0.05, 10, [sx * coreW * 0.48, y + storyH * 0.5 - 0.005, sz * coreW * 0.48]));
        }
      }
      timber.push(boxGeo(coreW * 1.02, 0.042, coreW * 1.02, [0, y + storyH - 0.005, 0]));
      if (tier === 0) {
        timber.push(boxGeo(0.24, 0.42, 0.05, [0, y + 0.205, coreW * 0.485]));
      }
      roofs.push(buildCurvedPagodaRoof(1.56 * s, y + storyH + 0.056));
      y += storyH + 0.2;
    }

    const spireParts: THREE.BufferGeometry[] = [
      boxGeo(0.24, 0.14, 0.24, [0, y + 0.07, 0]),
      latheGeo([[0.09, 0], [0.06, 0.08], [0.025, 0.16], [0.02, 0.72], [0.045, 0.78], [0.01, 0.86]], 16).translate(0, y + 0.14, 0),
    ];
    for (let r = 0; r < 9; r += 1) {
      spireParts.push(new THREE.TorusGeometry(0.062 - r * 0.002, 0.009, 8, 18).rotateX(Math.PI * 0.5).translate(0, y + 0.3 + r * 0.055, 0));
    }

    const steps = mergeSolid([
      boxGeo(1.76, 0.24, 1.76, [0, 0.12, 0]),
      boxGeo(0.56, 0.15, 0.16, [0, 0.085, 0.95]),
      boxGeo(0.52, 0.072, 0.14, [0, 0.046, 1.09]),
    ]);

    return {
      timberGeo: mergeSolid(timber),
      plasterGeo: mergeSolid(plaster),
      roofsGeo: mergeSolid(roofs),
      spireGeo: mergeSolid(spireParts),
      stoneStepsGeo: steps,
    };
  }, []);

  return (
    <group name="kofukuji_five_story_pagoda_root">
      <mesh name="granite_foundation_podium" geometry={stoneStepsGeo}>
        <meshStandardMaterial color="#8b8476" roughness={0.88} metalness={0.04} />
      </mesh>
      <mesh name="white_shikkui_plaster_walls" geometry={plasterGeo}>
        <meshStandardMaterial color="#ded8cb" roughness={0.82} metalness={0.02} />
      </mesh>
      <mesh name="aged_cedar_timber_frame" geometry={timberGeo}>
        <meshStandardMaterial color="#423127" roughness={0.78} metalness={0.04} />
      </mesh>
      <mesh name="curved_kawara_tile_roofs" geometry={roofsGeo}>
        <meshPhysicalMaterial color="#3c4246" roughness={0.62} metalness={0.14} clearcoat={0.18} clearcoatRoughness={0.55} />
      </mesh>
      <mesh name="bronze_sorin_nine_ring_spire" geometry={spireGeo}>
        <meshPhysicalMaterial color="#3b5e54" roughness={0.34} metalness={0.82} clearcoat={0.28} clearcoatRoughness={0.38} />
      </mesh>
      <RoundedBox name="pagoda_capstone" args={[0.36, 0.08, 0.36]} radius={0.015} position={[0, 2.86, 0]}>
        <meshStandardMaterial color="#383e42" roughness={0.68} metalness={0.15} />
      </RoundedBox>
    </group>
  );
}
