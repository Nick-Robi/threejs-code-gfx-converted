import * as THREE from "three";

function createLeafCutoutTextures() {
  const colorCanvas = document.createElement("canvas");
  colorCanvas.width = 256;
  colorCanvas.height = 256;
  const cCtx = colorCanvas.getContext("2d");

  const alphaCanvas = document.createElement("canvas");
  alphaCanvas.width = 256;
  alphaCanvas.height = 256;
  const aCtx = alphaCanvas.getContext("2d");

  if (cCtx && aCtx) {
    cCtx.fillStyle = "#2b6b2f";
    cCtx.fillRect(0, 0, 256, 256);
    const grad = cCtx.createLinearGradient(0, 256, 0, 0);
    grad.addColorStop(0, "#1f5927");
    grad.addColorStop(0.65, "#4da63f");
    grad.addColorStop(1, "#9ee05c");
    cCtx.fillStyle = grad;
    cCtx.fillRect(0, 0, 256, 256);
    cCtx.strokeStyle = "#b8f27c";
    cCtx.lineWidth = 4;
    cCtx.beginPath();
    cCtx.moveTo(128, 248);
    cCtx.lineTo(128, 18);
    cCtx.stroke();

    aCtx.fillStyle = "#000000";
    aCtx.fillRect(0, 0, 256, 256);
    aCtx.fillStyle = "#ffffff";
    aCtx.beginPath();
    aCtx.moveTo(128, 248);
    aCtx.bezierCurveTo(36, 210, 32, 94, 128, 12);
    aCtx.bezierCurveTo(224, 94, 220, 210, 128, 248);
    aCtx.closePath();
    aCtx.fill();
  }

  const map = new THREE.CanvasTexture(colorCanvas);
  map.colorSpace = THREE.SRGBColorSpace;
  map.needsUpdate = true;

  const alphaMap = new THREE.CanvasTexture(alphaCanvas);
  alphaMap.needsUpdate = true;
  return { map, alphaMap };
}

function createStemCurve(angle, lean, height) {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  return new THREE.CatmullRomCurve3([
    new THREE.Vector3(c * 0.06, 0.0, s * 0.06),
    new THREE.Vector3(c * (0.14 + lean * 0.25), height * 0.34, s * (0.14 + lean * 0.25)),
    new THREE.Vector3(c * (0.18 + lean * 0.65), height * 0.72, s * (0.18 + lean * 0.65)),
    new THREE.Vector3(c * (0.12 + lean), height, s * (0.12 + lean)),
  ]);
}

export function createScene() {
  const scene = new THREE.Scene();
  scene.name = "instanced_flora_scene";

  const root = new THREE.Group();
  root.name = "flora_cluster_root";

  const soilMat = new THREE.MeshStandardMaterial({
    color: "#3d2f24",
    roughness: 0.92,
    metalness: 0.0,
  });
  const soilMound = new THREE.Mesh(new THREE.CylinderGeometry(0.42, 0.56, 0.14, 20), soilMat);
  soilMound.name = "flora_soil_mound";
  soilMound.position.y = 0.07;
  root.add(soilMound);

  const stemMat = new THREE.MeshStandardMaterial({
    color: "#3f6934",
    roughness: 0.64,
    metalness: 0.04,
  });

  const stemSpecs = [
    { angle: 0.2, lean: 0.32, height: 1.18, radius: 0.036 },
    { angle: 2.25, lean: 0.38, height: 1.04, radius: 0.032 },
    { angle: 4.35, lean: 0.28, height: 0.96, radius: 0.03 },
  ];

  const curves = [];
  stemSpecs.forEach((spec, idx) => {
    const curve = createStemCurve(spec.angle, spec.lean, spec.height);
    curves.push(curve);
    const tubeGeo = new THREE.TubeGeometry(curve, 24, spec.radius, 10, false);
    const stemMesh = new THREE.Mesh(tubeGeo, stemMat);
    stemMesh.name = `flora_stem_${idx + 1}`;
    stemMesh.position.y = 0.08;
    root.add(stemMesh);
  });

  const { map, alphaMap } = createLeafCutoutTextures();
  const leafGeo = new THREE.PlaneGeometry(0.28, 0.42, 2, 4);
  leafGeo.translate(0, 0.21, 0);
  const leafMat = new THREE.MeshStandardMaterial({
    map,
    alphaMap,
    alphaTest: 0.5,
    side: THREE.DoubleSide,
    roughness: 0.55,
    metalness: 0.02,
  });

  const leavesPerStem = 12;
  const totalLeaves = curves.length * leavesPerStem;
  const leafInstances = new THREE.InstancedMesh(leafGeo, leafMat, totalLeaves);
  leafInstances.name = "flora_leaves_instanced";

  const dummy = new THREE.Object3D();
  const tint = new THREE.Color();
  let instanceIdx = 0;

  curves.forEach((curve, stemIdx) => {
    for (let i = 0; i < leavesPerStem; i += 1) {
      const t = 0.22 + (i / (leavesPerStem - 1)) * 0.76;
      const point = curve.getPointAt(t);
      const tangent = curve.getTangentAt(t);
      dummy.position.set(point.x, point.y + 0.08, point.z);
      const yaw = i * 2.39996 + stemIdx * 1.1;
      const pitch = 0.45 + (1.0 - t) * 0.55;
      dummy.rotation.set(pitch, yaw, tangent.x * 0.3);
      const scale = 0.65 + Math.sin(t * Math.PI) * 0.55;
      dummy.scale.set(scale, scale, scale);
      dummy.updateMatrix();
      leafInstances.setMatrixAt(instanceIdx, dummy.matrix);
      tint.setHSL(0.24 + ((i + stemIdx * 3) % 7) * 0.018, 0.62, 0.42 + t * 0.16);
      leafInstances.setColorAt(instanceIdx, tint);
      instanceIdx += 1;
    }
  });
  leafInstances.instanceMatrix.needsUpdate = true;
  if (leafInstances.instanceColor) {
    leafInstances.instanceColor.needsUpdate = true;
  }
  root.add(leafInstances);

  const budGeo = new THREE.SphereGeometry(0.055, 14, 12);
  const budMat = new THREE.MeshStandardMaterial({
    color: "#ffd966",
    emissive: "#ff9b1f",
    emissiveIntensity: 1.8,
    roughness: 0.3,
  });
  const budInstances = new THREE.InstancedMesh(budGeo, budMat, curves.length);
  budInstances.name = "flora_buds_instanced";
  curves.forEach((curve, idx) => {
    const tip = curve.getPointAt(1.0);
    dummy.position.set(tip.x, tip.y + 0.09, tip.z);
    dummy.rotation.set(0, 0, 0);
    dummy.scale.set(1, 1.25, 1);
    dummy.updateMatrix();
    budInstances.setMatrixAt(idx, dummy.matrix);
    budInstances.setColorAt(idx, new THREE.Color().setHSL(0.11 + idx * 0.03, 0.9, 0.62));
  });
  budInstances.instanceMatrix.needsUpdate = true;
  if (budInstances.instanceColor) {
    budInstances.instanceColor.needsUpdate = true;
  }
  root.add(budInstances);

  scene.add(root);
  const sun = new THREE.DirectionalLight(0xfff5e0, 2.0);
  sun.position.set(2.5, 4.5, 3.0);
  scene.add(sun);
  scene.add(new THREE.AmbientLight(0x9bc49a, 0.55));

  return scene;
}

export default createScene;
