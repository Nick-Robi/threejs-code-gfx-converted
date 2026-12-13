import * as THREE from "three";
export {
  V3,
  addPart,
  boxGeo,
  cylGeo,
  extrudePoly,
  latheGeo,
  mergeSolid,
  rboxGeo,
  tubeGeo,
} from "../corpus/lib/geom_kit.js";

export function addMuseumLights(scene) {
  const key = new THREE.DirectionalLight(0xfff6e8, 2.4);
  key.position.set(4.5, 8.0, 5.0);
  const rim = new THREE.DirectionalLight(0xa8c8f0, 1.0);
  rim.position.set(-4.5, 4.0, -5.0);
  scene.add(key, rim, new THREE.HemisphereLight(0xeef6ff, 0x3b3530, 0.8));
  return scene;
}
