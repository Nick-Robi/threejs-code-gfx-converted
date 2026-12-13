import { useMemo } from "react";
import * as THREE from "three";
import { latheGeo, mergeSolid } from "./rw_kit.js";

function createEngravedPewterTexture(): THREE.CanvasTexture {
  const c = document.createElement("canvas");
  c.width = 512;
  c.height = 512;
  const ctx = c.getContext("2d");
  if (ctx) {
    const grad = ctx.createLinearGradient(0, 0, 0, 512);
    grad.addColorStop(0, "#9ea1a4");
    grad.addColorStop(0.5, "#8a8d90");
    grad.addColorStop(1, "#74777a");
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, 512, 512);
    for (let i = 0; i < 420; i += 1) {
      const y = (i * 19) % 512;
      ctx.fillStyle = i % 2 === 0 ? "rgba(255,255,255,0.06)" : "rgba(20,22,25,0.08)";
      ctx.fillRect(0, y, 512, 2);
    }
    ctx.fillStyle = "#2d2f33";
    ctx.font = "italic 28px Georgia, serif";
    ctx.textAlign = "center";
    ctx.fillText("Belonging to the Congregation", 256, 170);
    ctx.fillText("under the Ministry of", 256, 222);
    ctx.fillText("A.D. 1788", 256, 274);
    ctx.strokeStyle = "#3a3c40";
    ctx.lineWidth = 2.5;
    ctx.beginPath();
    ctx.moveTo(96, 308);
    ctx.bezierCurveTo(176, 290, 336, 326, 416, 308);
    ctx.stroke();
  }
  const tex = new THREE.CanvasTexture(c);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.wrapS = THREE.RepeatWrapping;
  tex.wrapT = THREE.ClampToEdgeWrapping;
  tex.needsUpdate = true;
  return tex;
}

export default function GildedArcaneChalice() {
  const { cupOuterGeo, cupInnerGeo, stemFootGeo, pewterTex } = useMemo(() => {
    const outerCup = latheGeo(
      [
        [0.01, 0.62], [0.16, 0.63], [0.22, 0.68], [0.255, 0.78], [0.27, 0.94],
        [0.295, 1.14], [0.312, 1.24],
      ],
      48,
    );
    const uvAttr = outerCup.getAttribute("uv");
    const posAttr = outerCup.getAttribute("position");
    for (let i = 0; i < posAttr.count; i += 1) {
      const y = posAttr.getY(i);
      const v = Math.max(0, Math.min(1, (y - 0.62) / (1.24 - 0.62)));
      uvAttr.setY(i, v);
    }
    uvAttr.needsUpdate = true;
    const innerCup = latheGeo(
      [
        [0.312, 1.24], [0.302, 1.245], [0.285, 1.12], [0.24, 0.78], [0.18, 0.68], [0.01, 0.66],
      ],
      48,
    );
    const stemFoot = latheGeo(
      [
        [0.01, 0.0], [0.285, 0.0], [0.285, 0.018], [0.245, 0.042], [0.225, 0.064],
        [0.165, 0.088], [0.105, 0.11], [0.068, 0.132], [0.082, 0.158], [0.056, 0.19],
        [0.052, 0.25], [0.072, 0.36], [0.088, 0.45], [0.074, 0.52], [0.056, 0.56],
        [0.084, 0.585], [0.07, 0.61], [0.095, 0.628], [0.01, 0.63],
      ],
      48,
    );
    return {
      cupOuterGeo: mergeSolid([outerCup]),
      cupInnerGeo: mergeSolid([innerCup]),
      stemFootGeo: mergeSolid([stemFoot]),
      pewterTex: createEngravedPewterTexture(),
    };
  }, []);

  return (
    <group name="engraved_pewter_chalice_root">
      <mesh name="chalice_engraved_bell_cup" geometry={cupOuterGeo}>
        <meshPhysicalMaterial
          map={pewterTex}
          roughness={0.34}
          metalness={0.86}
          clearcoat={0.28}
          clearcoatRoughness={0.36}
        />
      </mesh>
      <mesh name="chalice_inner_bowl" geometry={cupInnerGeo}>
        <meshPhysicalMaterial
          color="#86898d"
          roughness={0.34}
          metalness={0.86}
          clearcoat={0.26}
          clearcoatRoughness={0.36}
        />
      </mesh>
      <mesh name="chalice_baluster_stem_and_foot" geometry={stemFootGeo}>
        <meshPhysicalMaterial
          color="#8f9296"
          roughness={0.3}
          metalness={0.88}
          clearcoat={0.32}
          clearcoatRoughness={0.32}
        />
      </mesh>
    </group>
  );
}
