import { THREE } from "./vendor_refs.mjs";
import { VIEW_RIM_NONE_EPS, VIEW_RIM_PROBES, accumulateProbeResidual, fitViewRim, viewProbeVector } from "./view_rim_fit.mjs";

const PROBE_RES = 256;
const PERTURBED_CAMERA = new THREE.Matrix4().compose(
  new THREE.Vector3(-2.3, 1.7, -1.9), new THREE.Quaternion().setFromEuler(new THREE.Euler(0.7, 2.1, 0.3)), new THREE.Vector3(1, 1, 1),
);

export function detectShaderToneMapped(mat) {
  const frag = typeof mat.fragmentShader === "string" ? mat.fragmentShader : "";
  return mat.toneMapped !== false && /tonemapping_fragment|\btoneMapping\s*\(/.test(frag);
}

export function sourceToneMapped(mat) {
  return mat.isShaderMaterial || mat.isRawShaderMaterial ? detectShaderToneMapped(mat) : mat.toneMapped !== false;
}

export function measureViewRim(renderer, scene, cam, covMat, probeUniform, sbUniform, material) {
  const rt = new THREE.WebGLRenderTarget(PROBE_RES, PROBE_RES, {
    format: THREE.RGBAFormat, type: THREE.FloatType, minFilter: THREE.NearestFilter, magFilter: THREE.NearestFilter,
    depthBuffer: false, stencilBuffer: false, samples: 0, generateMipmaps: false,
  });
  const prevSb = sbUniform.value.clone(), prevCam = cam.matrixWorld.clone(), prevInv = cam.matrixWorldInverse.clone();
  sbUniform.value.set(2, 2, -1, -1);
  const shot = (nv, azimuth) => {
    probeUniform.value.fromArray(viewProbeVector(nv, azimuth));
    renderer.setRenderTarget(rt); renderer.clear(true, false, false); renderer.render(scene, cam);
    const buf = new Float32Array(PROBE_RES * PROBE_RES * 4);
    renderer.readRenderTargetPixels(rt, 0, 0, PROBE_RES, PROBE_RES, buf);
    return buf;
  };
  try {
    scene.overrideMaterial = covMat;
    const coverage = shot();
    scene.overrideMaterial = null;
    const base = shot();
    cam.matrixWorld.copy(PERTURBED_CAMERA); cam.matrixWorldInverse.copy(PERTURBED_CAMERA).invert();
    const moved = accumulateProbeResidual(base, shot(), coverage);
    cam.matrixWorld.copy(prevCam); cam.matrixWorldInverse.copy(prevInv);
    if (Math.sqrt(moved.meanSq / 3) >= VIEW_RIM_NONE_EPS) {
      return { kind: "unfit", reason: "the shader reads the view matrix or view-space position, which the per-texel view probe cannot steer", rmse: Number(Math.sqrt(moved.meanSq / 3).toPrecision(6)) };
    }
    if (!material.userData?.t2aViewProbeSteerable) return { kind: "none" };
    const probes = VIEW_RIM_PROBES.map((p) => ({ ...p, ...accumulateProbeResidual(base, shot(p.nv, p.azimuth), coverage) }));
    return fitViewRim(probes, { doubleSided: material.side === THREE.DoubleSide || material.side === THREE.BackSide });
  } finally {
    scene.overrideMaterial = null;
    probeUniform.value.fromArray(viewProbeVector()); sbUniform.value.copy(prevSb); cam.matrixWorld.copy(prevCam); cam.matrixWorldInverse.copy(prevInv);
    rt.dispose();
  }
}

export async function measureNodeViewDependence(renderer, scene, cam, bakeMeshes, coverageMat, colourMats, makeRt, readRt) {
  const rt = makeRt(PROBE_RES, PROBE_RES), prevCam = cam.matrixWorld.clone(), prevInv = cam.matrixWorldInverse.clone();
  const shot = async (mat, moved) => {
    for (const bm of bakeMeshes) bm.material = mat;
    cam.matrixWorld.copy(moved ? PERTURBED_CAMERA : prevCam); cam.matrixWorldInverse.copy(cam.matrixWorld).invert();
    renderer.setRenderTarget(rt); await renderer.renderAsync(scene, cam);
    return readRt(renderer, rt, PROBE_RES, PROBE_RES);
  };
  try {
    const coverage = await shot(coverageMat, false);
    let worst = 0;
    for (const mat of colourMats) {
      const base = await shot(mat, false);
      worst = Math.max(worst, Math.sqrt(accumulateProbeResidual(base, await shot(mat, true), coverage).meanSq / 3));
    }
    if (worst < VIEW_RIM_NONE_EPS) return { kind: "none" };
    return { kind: "unfit", reason: "the node material's colour or emissive output changes with the camera, and the node bake cannot steer the view per texel", rmse: Number(worst.toPrecision(6)) };
  } finally {
    cam.matrixWorld.copy(prevCam); cam.matrixWorldInverse.copy(prevInv); rt.dispose();
  }
}
