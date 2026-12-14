import * as THREE from "three";

const VERTEX_SHADER = `
  varying vec3 vWorldPos;
  varying vec3 vWorldNormal;
  varying vec2 vUv;

  void main() {
    vUv = uv;
    vec4 worldPosition = modelMatrix * vec4(position, 1.0);
    vWorldPos = worldPosition.xyz;
    vWorldNormal = normalize(mat3(modelMatrix) * normal);
    gl_Position = projectionMatrix * viewMatrix * worldPosition;
  }
`;

const FRAGMENT_SHADER = `
  uniform float uTime;
  uniform vec3 uPrimaryColor;
  uniform vec3 uSecondaryColor;
  uniform vec3 uRimColor;

  varying vec3 vWorldPos;
  varying vec3 vWorldNormal;
  varying vec2 vUv;

  float triplanarGrid(vec3 p, vec3 n) {
    vec3 w = pow(abs(n), vec3(4.0));
    w /= max(w.x + w.y + w.z, 0.0001);
    vec2 gx = abs(fract(p.yz * 5.0 - 0.5) - 0.5);
    vec2 gy = abs(fract(p.xz * 5.0 - 0.5) - 0.5);
    vec2 gz = abs(fract(p.xy * 5.0 - 0.5) - 0.5);
    float lx = 1.0 - smoothstep(0.03, 0.07, min(gx.x, gx.y));
    float ly = 1.0 - smoothstep(0.03, 0.07, min(gy.x, gy.y));
    float lz = 1.0 - smoothstep(0.03, 0.07, min(gz.x, gz.y));
    return lx * w.x + ly * w.y + lz * w.z;
  }

  void main() {
    vec3 N = normalize(vWorldNormal);
    vec3 viewDir = normalize(cameraPosition - vWorldPos);
    float fresnel = pow(1.0 - max(dot(N, viewDir), 0.0), 2.8);

    float bandPhase = sin(vWorldPos.y * 14.0 + uTime * 1.5);
    float bands = smoothstep(-0.15, 0.25, bandPhase);
    float grid = triplanarGrid(vWorldPos, N);

    vec3 bodyColor = mix(uPrimaryColor, uSecondaryColor, bands);
    bodyColor = mix(bodyColor, vec3(0.98, 0.92, 0.64), grid * 0.65);
    vec3 finalColor = bodyColor + uRimColor * fresnel * 1.35;

    gl_FragColor = vec4(finalColor, 1.0);
  }
`;

export function createScene() {
  const scene = new THREE.Scene();
  scene.name = "stylized_orb_scene";

  const root = new THREE.Group();
  root.name = "arcane_orb_root";

  const orbMaterial = new THREE.ShaderMaterial({
    uniforms: {
      uTime: { value: 0.0 },
      uPrimaryColor: { value: new THREE.Color("#182b5c") },
      uSecondaryColor: { value: new THREE.Color("#d94a7b") },
      uRimColor: { value: new THREE.Color("#4ff2ff") },
    },
    vertexShader: VERTEX_SHADER,
    fragmentShader: FRAGMENT_SHADER,
  });

  const ringMaterial = new THREE.ShaderMaterial({
    uniforms: {
      uTime: { value: 0.0 },
      uPrimaryColor: { value: new THREE.Color("#2b1b47") },
      uSecondaryColor: { value: new THREE.Color("#f09b2c") },
      uRimColor: { value: new THREE.Color("#ffe580") },
    },
    vertexShader: VERTEX_SHADER,
    fragmentShader: FRAGMENT_SHADER,
  });

  const orbMesh = new THREE.Mesh(new THREE.IcosahedronGeometry(0.55, 5), orbMaterial);
  orbMesh.name = "stylized_orb_core";
  orbMesh.position.y = 0.82;
  root.add(orbMesh);

  const innerRing = new THREE.Mesh(new THREE.TorusGeometry(0.76, 0.045, 20, 64), ringMaterial);
  innerRing.name = "arcane_ring_inner";
  innerRing.position.y = 0.82;
  innerRing.rotation.set(0.55, 0.25, 0.15);
  root.add(innerRing);

  const outerRing = new THREE.Mesh(new THREE.TorusGeometry(0.94, 0.032, 18, 72), ringMaterial);
  outerRing.name = "arcane_ring_outer";
  outerRing.position.y = 0.82;
  outerRing.rotation.set(-0.42, 0.85, 0.35);
  root.add(outerRing);

  const standMesh = new THREE.Mesh(new THREE.CylinderGeometry(0.28, 0.42, 0.2, 24), ringMaterial);
  standMesh.name = "arcane_orb_pedestal";
  standMesh.position.y = 0.1;
  root.add(standMesh);

  const cradleMesh = new THREE.Mesh(new THREE.CylinderGeometry(0.11, 0.18, 0.14, 24), ringMaterial);
  cradleMesh.name = "arcane_orb_cradle";
  cradleMesh.position.y = 0.23;
  root.add(cradleMesh);

  scene.add(root);
  return scene;
}

export default createScene;
