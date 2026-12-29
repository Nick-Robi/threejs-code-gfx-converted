import { THREE } from "./vendor_refs.mjs";
import { toBase64 } from "./clock.mjs";
import { extractRawPartsFromScene } from "./scene_extract.mjs";
import { createSurfaceSampler } from "./motion_surface.mjs";

const MAX_INTERVALS = 120;

function validComponent(node, { propertyName, propertyIndex }) {
  if (propertyIndex == null) return true;
  if (propertyName === "morphTargetInfluences") {
    const index = node.morphTargetDictionary?.[propertyIndex] ?? Number(propertyIndex);
    return Number.isInteger(index) && index >= 0 && index < node.morphTargetInfluences.length;
  }
  return ["x", "y", "z"].includes(propertyIndex) || (propertyName === "quaternion" && propertyIndex === "w");
}

function clipPlayer(root, clip) {
  if (!clip.tracks?.length || !clip.validate?.()) throw new Error("Invalid Three.js animation clip.");
  for (const track of clip.tracks) {
    const binding = THREE.PropertyBinding.parseTrackName(track.name);
    const node = THREE.PropertyBinding.findNode(root, binding.nodeName);
    if (!node || binding.objectName || !["position", "quaternion", "rotation", "scale", "morphTargetInfluences"].includes(binding.propertyName)
        || !node[binding.propertyName] || !validComponent(node, binding)) {
      throw new Error(`Unsupported animation track: ${track.name}`);
    }
  }
  const mixer = new THREE.AnimationMixer(root);
  const action = mixer.clipAction(clip).setLoop(THREE.LoopOnce, 1);
  action.clampWhenFinished = true;
  action.play();
  return time => {
    action.paused = false;
    mixer.setTime(time);
  };
}

export function configureMotion(harness, out) {
  const root = out.scene ?? out;
  const update = !out.isObject3D && typeof out.update === "function" ? out.update.bind(out) : null;
  harness.userUpdateFn = update;
  harness.motionInfo = null;
  harness.captureSurface = false;
  if (out.animation === false) return;
  const clip = update ? null : out.animations?.[0] ?? root.animations?.[0];
  const settings = out.animation;
  if (!update && !clip) {
    if (settings) throw new Error("Animation requires an update function or a Three.js animation clip.");
    return;
  }
  const duration = settings?.duration ?? clip?.duration ?? 1;
  const looped = settings?.loop ?? false;
  const minKeys = looped ? 2 : 1;
  const keys = settings?.keys ?? Math.max(minKeys, Math.min(MAX_INTERVALS, Math.ceil(duration * 24)));
  const name = settings?.name ?? (clip?.name || "Motion");
  if (!Number.isFinite(duration) || !(Math.fround(duration) > 0) || !Number.isFinite(Math.fround(duration)) ||
      !Number.isInteger(keys) || keys < minKeys || keys > MAX_INTERVALS || typeof looped !== "boolean" ||
      typeof name !== "string" || !name.trim() || (settings != null && (typeof settings !== "object" || Array.isArray(settings)))) {
    throw new Error(`Invalid animation metadata. Expected positive duration, ${minKeys} to ${MAX_INTERVALS} key intervals, boolean loop and a name.`);
  }
  const times = Array.from({ length: keys + 1 }, (_, i) => i === keys ? duration : i * duration / keys);
  if (times.some((t, i) => i && Math.fround(t) <= Math.fround(times[i - 1]))) throw new Error("Indistinct animation timestamps.");
  if (clip) harness.userUpdateFn = clipPlayer(root, clip);
  if (settings?.surface !== undefined && typeof settings.surface !== "boolean") throw new Error("Animation surface must be boolean.");
  harness.captureSurface = settings?.surface === true;
  harness.motionInfo = { name, times, looped };
}

export function motionVertexClasses(count) {
  // WHY(invariant): `vertexClassB64` must distinguish coincident vertices whose trajectories are only sampled after welding.
  const classes = new Uint32Array(count);
  for (let i = 0; i < count; i++) classes[i] = i;
  return toBase64(classes);
}

function checkTopology(source, current, id) {
  const a = source.index, b = current.index;
  if (source.attributes.position?.count !== current.attributes.position?.count ||
      source.attributes.normal?.count !== current.attributes.normal?.count || a?.count !== b?.count) {
    throw new Error(`Animation changed vertex or index topology for ${id}.`);
  }
  if (a) {
    for (let i = 0; i < a.count; i++) {
      if (a.getX(i) !== b.getX(i)) throw new Error(`Animation changed index topology for ${id}.`);
    }
  }
}

function drawLayout(mesh) {
  const { drawRange, groups } = mesh.geometry;
  const materials = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
  return JSON.stringify([drawRange, groups, materials.map(m => [m?.uuid, m?.visible]), mesh.count]);
}

function freezeNode(mesh) {
  const { attributes, index } = mesh.geometry;
  const count = attr => attr && { count: attr.count };
  // WHY(invariant): `sliceGeometryByRange` renumbers each group, so different source triangles can have identical local indices.
  const topology = { attributes: { position: count(attributes.position), normal: count(attributes.normal) }, index: index?.clone() };
  return { mesh, topology, layout: drawLayout(mesh) };
}

function validateSource(scene, nodes) {
  let index = 0;
  scene.traverse(obj => {
    if (!obj.geometry) return;
    const frozen = nodes[index++];
    if (frozen?.mesh !== obj || frozen.layout !== drawLayout(obj)) throw new Error("Animation changed scene topology.");
    checkTopology(frozen.topology, obj.geometry, obj.uuid);
    for (const attr of [obj.geometry.attributes.position, obj.geometry.attributes.normal]) {
      if (!attr) continue;
      const data = attr.array;
      for (let i = 0; i < data.length; i++) {
        if (!Number.isFinite(data[i])) throw new Error("Nonfinite animation vertex data.");
      }
    }
    if (obj.morphTargetInfluences?.some(weight => !Number.isFinite(weight))) throw new Error("Nonfinite animation morph weight.");
  });
  if (index !== nodes.length) throw new Error("Animation changed scene topology.");
}

function deltaAttribute(base, current, matrix, normal = false) {
  if (!base) return;
  if (base.itemSize !== 3 || current.itemSize !== 3) throw new Error("Animation requires three-component vertex channels.");
  const before = new THREE.Vector3(), after = new THREE.Vector3();
  let data;
  for (let i = 0; i < base.count; i++) {
    before.fromBufferAttribute(base, i);
    after.fromBufferAttribute(current, i);
    if (before.equals(after)) continue;
    if (normal) after.applyNormalMatrix(matrix).sub(before.applyNormalMatrix(matrix));
    else after.sub(before).applyMatrix3(matrix);
    if (!Number.isFinite(Math.fround(after.x)) || !Number.isFinite(Math.fround(after.y)) || !Number.isFinite(Math.fround(after.z))) {
      throw new Error("Nonfinite animation delta.");
    }
    if (!after.lengthSq()) continue;
    data ??= new Float32Array(base.count * 3);
    after.toArray(data, i * 3);
  }
  if (data) return toBase64(data);
}

function relativeTransform(world, frozen) {
  if (world.equals(frozen)) return;
  const relative = new THREE.Matrix4().multiplyMatrices(world, frozen.clone().invert());
  const p = new THREE.Vector3(), q = new THREE.Quaternion(), s = new THREE.Vector3();
  relative.decompose(p, q, s);
  q.normalize();
  const composed = new THREE.Matrix4().compose(p, q, s);
  if (relative.determinant() <= 0 || relative.elements.some((v, i) =>
    !Number.isFinite(Math.fround(v)) || !(Math.abs(v - composed.elements[i]) <= 1e-6 * Math.max(1, Math.abs(v))))) {
    throw new Error("Animation requires finite transforms without shear, singular scales or winding changes.");
  }
  return { position: p.toArray(), rotation: q.toArray(), scale: s.toArray() };
}

function partMotion(frozen, current, id) {
  if (current.sourceMesh !== frozen.sourceMesh) throw new Error(`Animation changed source mesh for ${id}.`);
  checkTopology(frozen.geometry, current.geometry, id);
  const base = frozen.geometry.attributes, next = current.geometry.attributes;
  const transform = relativeTransform(current.worldMatrix, frozen.worldMatrix);
  const positionsB64 = deltaAttribute(base.position, next.position, new THREE.Matrix3().setFromMatrix4(frozen.worldMatrix));
  const normalsB64 = deltaAttribute(base.normal, next.normal, new THREE.Matrix3().getNormalMatrix(frozen.worldMatrix), true);
  if (!transform && !positionsB64 && !normalsB64) return;
  const entry = { id };
  if (transform) entry.transform = transform;
  if (positionsB64) entry.positionsB64 = positionsB64;
  if (normalsB64) entry.normalsB64 = normalsB64;
  return entry;
}

function hasVertices(part) {
  return part.geometry.attributes.position?.count > 0;
}

export function createMotionSampler(harness, source, transfer, options, displacement, surfaceMotion = false) {
  const frozen = source.filter(hasVertices);
  const ids = transfer.map(part => part.id);
  if (frozen.some(part => part.sourceMesh.isSkinnedMesh)) throw new Error("Motion capture does not support skinned meshes.");
  if (displacement.sourceFeatures.length) throw new Error("Motion capture does not support vertex shader displacement.");
  if (frozen.some(part => !part.worldMatrix.determinant())) throw new Error("Motion capture requires invertible frozen transforms.");
  const { scene, motionInfo: { times, looped } } = harness;
  const nodes = [];
  scene.traverse(obj => { if (obj.geometry) nodes.push(freezeNode(obj)); });
  function pose(index) {
    const time = times[index];
    const result = harness.userUpdateFn(time, index ? time - times[index - 1] : 0);
    if (typeof result?.then === "function") throw new Error("Motion capture requires synchronous update(time, dt).");
    validateSource(scene, nodes);
    const parts = extractRawPartsFromScene(scene, options).parts.filter(hasVertices);
    if (parts.length !== frozen.length) throw new Error("Animation changed part topology.");
    const frame = [];
    for (let i = 0; i < parts.length; i++) {
      const entry = partMotion(frozen[i], parts[i], ids[i]);
      if (entry) frame.push(entry);
    }
    return { parts, frame };
  }
  const surface = harness.captureSurface || surfaceMotion ? createSurfaceSampler(harness, frozen, ids, pose) : null;
  let firstFrame;
  return function sample(index) {
    if (!Number.isInteger(index) || index < 0 || index >= times.length) throw new RangeError("Invalid motion frame index.");
    if (looped && index === times.length - 1) {
      const first = firstFrame ?? sample(0);
      return surface ? first.then(entries => entries.map(({ restColorsB64, surfaceDepthWrite, ...entry }) => entry)) : first;
    }
    if (!index && firstFrame) return firstFrame;
    const frame = surface ? surface(index) : pose(index).frame;
    if (index === 0) firstFrame = frame;
    return frame;
  };
}
