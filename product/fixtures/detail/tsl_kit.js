import * as THREE from "three/webgpu";
import {
  clamp, float, mix, mx_fractal_noise_float, normalMap, positionWorld, texture, uv, vec2, vec3,
} from "three/tsl";
import { buildMicroPbrMaps } from "./micro_textures";

export function makeTslMicroMaterial(name, physOpts, microOpts) {
  const rep = microOpts.repeat ?? [5, 5];
  const maps = buildMicroPbrMaps(THREE, { ...microOpts, repeat: [1, 1] });
  const uvScaled = uv().mul(vec2(rep[0], rep[1]));
  const worldWear = mx_fractal_noise_float(positionWorld.mul(microOpts.worldScale ?? 4.2), 3, 2.0, 0.5).mul(0.5).add(0.5);
  const albSample = texture(maps.map, uvScaled).rgb;
  const rghSample = texture(maps.roughnessMap, uvScaled).g;
  const metSample = texture(maps.metalnessMap, uvScaled).b;
  const nScale = microOpts.normalScale ?? 1.15;

  const mat = new THREE.MeshPhysicalNodeMaterial({
    name,
    ...physOpts,
  });
  mat.colorNode = albSample.mul(mix(float(0.84), float(1.14), worldWear));
  mat.roughnessNode = clamp(rghSample.add(worldWear.sub(0.5).mul(0.14)), 0.04, 0.98);
  mat.metalnessNode = clamp(metSample, 0.0, 1.0);
  mat.normalNode = normalMap(texture(maps.normalMap, uvScaled), vec2(nScale, nScale));
  return mat;
}
