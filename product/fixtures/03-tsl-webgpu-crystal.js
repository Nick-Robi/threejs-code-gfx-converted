import * as THREE from "three/webgpu";
import {
  abs,
  clamp,
  cos,
  float,
  mix,
  normalLocal,
  positionLocal,
  positionWorld,
  pow,
  sin,
  smoothstep,
  vec3,
} from "three/tsl";

function createCrystalNodeMaterial() {
  const mat = new THREE.MeshPhysicalNodeMaterial({
    ior: 1.56,
    clearcoat: 0.9,
    clearcoatRoughness: 0.1,
    iridescence: 0.65,
    iridescenceIOR: 1.38,
  });

  const facetRipple = sin(positionLocal.y.mul(12.0).add(positionLocal.x.mul(7.0)))
    .mul(cos(positionLocal.z.mul(9.0)))
    .mul(0.024);
  const ridgeSteps = abs(sin(positionLocal.y.mul(6.5))).mul(0.018);
  const displacedPos = positionLocal.mul(float(1.0).add(facetRipple.add(ridgeSteps)));
  mat.positionNode = displacedPos;

  const strata = sin(positionWorld.y.mul(8.5).add(positionWorld.x.mul(4.0)))
    .mul(0.5)
    .add(0.5);
  const crossFacet = abs(
    cos(positionWorld.x.mul(6.0).sub(positionWorld.z.mul(5.5))),
  );
  const coreHeight = clamp(positionWorld.y.div(1.6), 0.0, 1.0);

  const deepAmethyst = vec3(0.11, 0.07, 0.28);
  const cyanQuartz = vec3(0.14, 0.72, 0.88);
  const paleTip = vec3(0.84, 0.95, 1.0);
  const midColor = mix(deepAmethyst, cyanQuartz, smoothstep(0.15, 0.82, strata));
  mat.colorNode = mix(midColor, paleTip, pow(coreHeight, float(1.7)));

  mat.roughnessNode = clamp(
    float(0.08).add(crossFacet.mul(0.24)).add(float(1.0).sub(coreHeight).mul(0.12)),
    0.06,
    0.48,
  );
  mat.metalnessNode = clamp(smoothstep(0.55, 0.95, crossFacet).mul(0.35), 0.0, 0.45);

  const veinGlow = pow(smoothstep(0.72, 0.99, strata.mul(crossFacet)), float(2.2));
  mat.emissiveNode = vec3(0.18, 0.92, 1.0).mul(veinGlow.mul(2.4));

  return mat;
}

function createCrystalShardGeometry(radius, height, topTipHeight) {
  const shaft = new THREE.CylinderGeometry(radius * 0.72, radius, height, 6, 12);
  shaft.translate(0, height * 0.5, 0);
  const tip = new THREE.ConeGeometry(radius * 0.72, topTipHeight, 6, 4);
  tip.translate(0, height + topTipHeight * 0.5 - 0.005, 0);
  return { shaft, tip };
}

export function createScene() {
  const scene = new THREE.Scene();
  scene.name = "tsl_webgpu_crystal_scene";

  const root = new THREE.Group();
  root.name = "crystal_cluster_root";

  const crystalMat = createCrystalNodeMaterial();
  const rockMat = new THREE.MeshStandardNodeMaterial();
  const rockNoise = sin(positionWorld.x.mul(9.0))
    .mul(cos(positionWorld.z.mul(8.0)))
    .mul(0.5)
    .add(0.5);
  rockMat.colorNode = mix(vec3(0.13, 0.14, 0.16), vec3(0.24, 0.25, 0.28), rockNoise);
  rockMat.roughnessNode = float(0.84);
  rockMat.metalnessNode = float(0.06);

  const plinthGeo = new THREE.CylinderGeometry(0.55, 0.68, 0.22, 8, 2);
  const plinth = new THREE.Mesh(plinthGeo, rockMat);
  plinth.name = "basalt_plinth";
  plinth.position.y = 0.11;
  root.add(plinth);

  const shardSpecs = [
    { name: "crystal_main", r: 0.22, h: 1.12, tip: 0.36, pos: [0, 0.18, 0], rot: [0.04, 0.2, -0.03] },
    { name: "crystal_left", r: 0.15, h: 0.78, tip: 0.26, pos: [-0.28, 0.16, 0.1], rot: [0.16, 0.6, 0.34] },
    { name: "crystal_right", r: 0.14, h: 0.72, tip: 0.24, pos: [0.27, 0.16, -0.08], rot: [-0.18, -0.5, -0.31] },
    { name: "crystal_rear", r: 0.13, h: 0.64, tip: 0.22, pos: [0.04, 0.16, -0.28], rot: [-0.36, 0.1, 0.08] },
    { name: "crystal_front", r: 0.11, h: 0.48, tip: 0.18, pos: [0.12, 0.15, 0.26], rot: [0.38, -0.25, -0.12] },
  ];

  for (const spec of shardSpecs) {
    const group = new THREE.Group();
    group.name = spec.name;
    group.position.set(spec.pos[0], spec.pos[1], spec.pos[2]);
    group.rotation.set(spec.rot[0], spec.rot[1], spec.rot[2]);
    const { shaft, tip } = createCrystalShardGeometry(spec.r, spec.h, spec.tip);
    const shaftMesh = new THREE.Mesh(shaft, crystalMat);
    shaftMesh.name = `${spec.name}_shaft`;
    const tipMesh = new THREE.Mesh(tip, crystalMat);
    tipMesh.name = `${spec.name}_tip`;
    group.add(shaftMesh, tipMesh);
    root.add(group);
  }

  scene.add(root);
  const key = new THREE.DirectionalLight(0xffffff, 2.2);
  key.position.set(3, 5, 3);
  scene.add(key);
  scene.add(new THREE.AmbientLight(0x88b4ff, 0.5));

  return scene;
}

export default createScene;
