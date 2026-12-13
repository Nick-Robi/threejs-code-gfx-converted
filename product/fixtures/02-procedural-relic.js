import * as THREE from "three";

function createProceduralMarbleMaterial() {
  const material = new THREE.MeshStandardMaterial({
    color: new THREE.Color("#e8e2d5"),
    roughness: 0.42,
    metalness: 0.15,
    emissive: new THREE.Color("#ff8a24"),
    emissiveIntensity: 3.0,
  });

  material.onBeforeCompile = (shader) => {
    shader.vertexShader = shader.vertexShader
      .replace(
        "#include <common>",
        `#include <common>
        varying vec3 vRelicWorldPos;
        varying vec3 vRelicLocalPos;`,
      )
      .replace(
        "#include <begin_vertex>",
        `#include <begin_vertex>
        vRelicLocalPos = position;
        float fluteWave = sin(atan(position.z, position.x) * 10.0) * 0.018;
        float ridgeDisp = sin(position.y * 14.0 + position.x * 6.0) * 0.012;
        transformed += normal * (fluteWave + ridgeDisp);`,
      )
      .replace(
        "#include <worldpos_vertex>",
        `#include <worldpos_vertex>
        vRelicWorldPos = (modelMatrix * vec4(transformed, 1.0)).xyz;`,
      );

    shader.fragmentShader = shader.fragmentShader
      .replace(
        "#include <common>",
        `#include <common>
        varying vec3 vRelicWorldPos;
        varying vec3 vRelicLocalPos;
        float relicHash(vec3 p) {
          p = fract(p * 0.3183099 + vec3(0.1, 0.2, 0.3));
          p *= 17.0;
          return fract(p.x * p.y * p.z * (p.x + p.y + p.z));
        }
        float relicNoise(vec3 x) {
          vec3 i = floor(x);
          vec3 f = fract(x);
          f = f * f * (3.0 - 2.0 * f);
          return mix(
            mix(mix(relicHash(i + vec3(0,0,0)), relicHash(i + vec3(1,0,0)), f.x),
                mix(relicHash(i + vec3(0,1,0)), relicHash(i + vec3(1,1,0)), f.x), f.y),
            mix(mix(relicHash(i + vec3(0,0,1)), relicHash(i + vec3(1,0,1)), f.x),
                mix(relicHash(i + vec3(0,1,1)), relicHash(i + vec3(1,1,1)), f.x), f.y),
            f.z
          );
        }
        float relicFbm(vec3 p) {
          float v = 0.0;
          float a = 0.5;
          for (int i = 0; i < 4; i++) {
            v += a * relicNoise(p);
            p = p * 2.07 + vec3(3.1, 1.7, 2.3);
            a *= 0.5;
          }
          return v;
        }`,
      )
      .replace(
        "#include <color_fragment>",
        `#include <color_fragment>
        float turb = relicFbm(vRelicWorldPos * 3.8);
        float veinCoord = vRelicWorldPos.x * 5.2 + vRelicWorldPos.y * 2.6 + turb * 4.5;
        float goldVein = smoothstep(0.84, 0.96, abs(sin(veinCoord)));
        vec3 marbleDark = vec3(0.24, 0.22, 0.21);
        vec3 marbleLight = vec3(0.91, 0.88, 0.82);
        vec3 goldTint = vec3(0.94, 0.72, 0.26);
        vec3 baseMarble = mix(marbleDark, marbleLight, smoothstep(0.25, 0.78, turb));
        diffuseColor.rgb = mix(baseMarble, goldTint, goldVein);`,
      )
      .replace(
        "#include <roughnessmap_fragment>",
        `#include <roughnessmap_fragment>
        float rTurb = relicFbm(vRelicWorldPos * 4.5);
        float rVein = smoothstep(0.84, 0.96, abs(sin(vRelicWorldPos.x * 5.2 + vRelicWorldPos.y * 2.6 + rTurb * 4.5)));
        roughnessFactor = clamp(mix(0.54, 0.16, rVein) + (rTurb - 0.5) * 0.14, 0.08, 0.92);`,
      )
      .replace(
        "#include <metalnessmap_fragment>",
        `#include <metalnessmap_fragment>
        float mTurb = relicFbm(vRelicWorldPos * 3.8);
        float mVein = smoothstep(0.84, 0.96, abs(sin(vRelicWorldPos.x * 5.2 + vRelicWorldPos.y * 2.6 + mTurb * 4.5)));
        metalnessFactor = mix(0.04, 0.95, mVein);`,
      )
      .replace(
        "#include <emissivemap_fragment>",
        `#include <emissivemap_fragment>
        float band = smoothstep(0.06, 0.015, abs(fract(vRelicWorldPos.y * 2.4) - 0.5));
        float glyph = smoothstep(0.62, 0.88, sin(atan(vRelicLocalPos.z, vRelicLocalPos.x) * 12.0));
        float runeMask = band * glyph * step(0.45, vRelicWorldPos.y) * step(vRelicWorldPos.y, 1.55);
        totalEmissiveRadiance *= runeMask;`,
      );
  };
  material.customProgramCacheKey = () => "three2asset-procedural-relic-v1";
  return material;
}

export function createScene() {
  const scene = new THREE.Scene();
  scene.name = "procedural_relic_scene";

  const relicRoot = new THREE.Group();
  relicRoot.name = "relic_root";

  const marbleMat = createProceduralMarbleMaterial();
  const bronzeMat = new THREE.MeshStandardMaterial({
    color: "#7a5b32",
    metalness: 0.88,
    roughness: 0.28,
  });

  const baseGeo = new THREE.CylinderGeometry(0.46, 0.58, 0.26, 32, 8);
  const baseMesh = new THREE.Mesh(baseGeo, bronzeMat);
  baseMesh.name = "relic_plinth";
  baseMesh.position.y = 0.13;
  relicRoot.add(baseMesh);

  const lathePoints = [
    new THREE.Vector2(0.32, 0.0),
    new THREE.Vector2(0.24, 0.25),
    new THREE.Vector2(0.38, 0.65),
    new THREE.Vector2(0.44, 0.95),
    new THREE.Vector2(0.28, 1.24),
    new THREE.Vector2(0.18, 1.48),
    new THREE.Vector2(0.02, 1.66),
  ];
  const vesselGeo = new THREE.LatheGeometry(lathePoints, 48);
  const vesselMesh = new THREE.Mesh(vesselGeo, marbleMat);
  vesselMesh.name = "relic_vessel";
  vesselMesh.position.y = 0.26;
  relicRoot.add(vesselMesh);

  const haloGeo = new THREE.TorusGeometry(0.64, 0.045, 24, 64);
  const haloMesh = new THREE.Mesh(haloGeo, bronzeMat);
  haloMesh.name = "relic_halo_ring";
  haloMesh.position.set(0, 1.18, 0);
  haloMesh.rotation.set(0.28, 0.42, 0.12);
  relicRoot.add(haloMesh);

  scene.add(relicRoot);

  const keyLight = new THREE.DirectionalLight(0xffffff, 2.4);
  keyLight.position.set(3, 5, 4);
  scene.add(keyLight);
  scene.add(new THREE.AmbientLight(0xd8e0ff, 0.4));

  return scene;
}

export default createScene;
