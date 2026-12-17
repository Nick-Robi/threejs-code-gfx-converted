import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { brotliDecompressSync } from "node:zlib";
import { BufferAttribute, BufferGeometry, Mesh, MeshBasicMaterial, Vector3 } from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import { MeshoptDecoder } from "three/addons/libs/meshopt_decoder.module.js";

const root = fileURLToPath(new URL("../../../", import.meta.url));
const embedded = process.argv[2];
const code = readFileSync(join(root, "product/crates/t2a-export/src/physics_scripts.rs"), "utf8")
  .match(/const WEB_RUNTIME: &str = r#"([\s\S]*?)"#;/)[1];
const preamble = 'const T2A_PHYSICS_IR = {wind:[0.1,0,0]}, T2A_TINY_NEDO_PAYLOAD = null;';
const m = await import(embedded ? pathToFileURL(embedded).href : "data:text/javascript;base64," + Buffer.from(preamble + code).toString("base64"));
if (embedded) {
  assert.ok(m.T2A_TINY_NEDO_PAYLOAD.restParticles.length);
  assert.deepEqual(m.T2A_TINY_NEDO_PAYLOAD.garmentMeshes, ["Skirt_Pleated"]);
  assert.ok(m.TINY_NEDO_WGSL.includes("colliders") && m.TINY_NEDO_WGSL.includes("src.w == 0.0"));
  const dispatches = [], mockDevice = {
    queue: { writeBuffer() {}, submit() {} }, createBuffer: (o) => ({ ...o, destroy() {} }), createShaderModule: (o) => o, createBindGroupLayout: (o) => o, createPipelineLayout: (o) => o,
    createComputePipeline: (o) => ({ entryPoint: o.compute.entryPoint }), createBindGroup: (o) => o,
    createCommandEncoder: () => ({ beginComputePass: () => ({ setPipeline(p) { dispatches.push(p.entryPoint); }, setBindGroup() {}, dispatchWorkgroups() {}, end() {} }), finish: () => ({}) }),
  };
  const disp = m.createTinyNedoWebGpuDispatcher(mockDevice); disp.dispatch(1 / 60); disp.destroy();
  if (dispatches[0] !== "integrate" || dispatches.filter((x) => x === "relax_constraints").length < 6 || dispatches.at(-1) !== "finalize_vel") throw new Error("bad dispatch: " + dispatches.join(","));
  let normalsRecomputed = 0; const skirtPos = { array: new Float32Array([0, 0.9, 0.15, 0, 0.6, 0.22]), count: 2, needsUpdate: false };
  const skirtMesh = { name: "Skirt_Pleated", isMesh: true, visible: true, geometry: { attributes: { position: skirtPos }, computeVertexNormals() { normalsRecomputed++; } } };
  const h1 = { name: "Hair_Lock_0", isMesh: true, visible: true }, h2 = { name: "Hair_Lock_1", isMesh: true, visible: true }, bodyMesh = { name: "Body_Base", isMesh: true, visible: true };
  const root = { name: "T2A_Assembly", children: [{ name: "T2A_Part_Hair", visible: true, children: [h1, h2] }, { name: "T2A_Part_Bottom", visible: true, children: [skirtMesh] }, { name: "T2A_Part_Body", visible: true, children: [bodyMesh] }] };
  if (m.setWardrobeZoneVisible(root, "Hair", false) !== 2 || h1.visible || h2.visible) throw new Error("failed hiding Hair");
  if (m.setWardrobeZoneVisible(root, "hair_style", true) !== 2 || !h1.visible || !h2.visible) throw new Error("failed showing Hair");
  if (m.setWardrobeZoneVisible(root, "body", false) !== 0 || !bodyMesh.visible || m.setWardrobeZoneVisible(root, "nonexistent", false) !== 0) throw new Error("bad wardrobe edge cases");
  const rt = new m.TinyNedoClothRuntime(m.T2A_TINY_NEDO_PAYLOAD, root); for (let k = 0; k < 5; k++) rt.step(1 / 60);
  if (Math.abs(skirtPos.array[1] - 0.9) > 1e-6 || !Number.isFinite(skirtPos.array[4]) || Math.abs(skirtPos.array[4] - 0.6) < 1e-4) throw new Error("cloth solver did not update mesh vertices");
  if (!skirtPos.needsUpdate || normalsRecomputed < 5) throw new Error("mesh buffer not marked dirty or normals not updated");
}

const legs = ["slacksL", "slacksR"];
const names = ["Mantle", "Yoke", ...legs];
function fixtureGlb() {
  const vertices = new Float32Array([0,0,0, 0.08,0,0, 0,0.11,0, 0.08,0.11,0, 0,0.22,0.02, 0.08,0.22,0.02]);
  const indices = new Uint16Array([4,2,5, 5,2,3, 2,0,3, 3,0,1]);
  const bin = Buffer.concat([Buffer.from(vertices.buffer), Buffer.from(indices.buffer)]);
  const json = JSON.stringify({
    asset: { version: "2.0" }, scene: 0, scenes: [{nodes:[0,1,2,3]}],
    nodes: names.map((name,i) => ({name:name+"_mesh", mesh:0, translation:[0.2*i-0.5,0.35,0.08], scale:[1.25,1,0.75]})),
    meshes: [{ primitives:[{attributes:{POSITION:0},indices:1}] }],
    accessors: [
      {bufferView:0, componentType:5126, type:"VEC3", count:6, min:[0,0,0], max:[0.08,0.22,0.02]},
      {bufferView:1, componentType:5123, type:"SCALAR", count:indices.length}
    ],
    bufferViews:[{buffer:0, byteLength:vertices.byteLength},{buffer:0, byteOffset:vertices.byteLength, byteLength:indices.byteLength}],
    buffers:[{byteLength:bin.length}]
  });
  const body = Buffer.from(json.padEnd(Math.ceil(json.length/4)*4));
  const header = (...values) => Buffer.from(new Uint32Array(values).buffer);
  return Buffer.concat([header(0x46546c67,2,28+body.length+bin.length,body.length,0x4e4f534a),body,header(bin.length,0x004e4942),bin]);
}

// WHY(compat): `fixtureGlb` uses Brotli-wrapped gltfpack 1.3 -cc -kn -km -ke output on CI hosts without gltfpack.
const packedFixture = "G7sHAKwK4jFuVCMvp/bF7V88JegGhOzhft4qhN4C11pRfxGhCTTQgSfpwAa2BIAAVXVSiBt7VZwkbYrwVHjoH7Cp1RbdOixdfZOlx+v4+9XHrRJaWtEM4zdvI1OjL6vBiw7tQA/pxE9FOE8MSrH1woetfsLFBjwEgEEAog/s8GEKRfKhsd4EumEIfbDraErQ6s+bFvIhqQIHBcE/EvFjL/yeWBkza5c/qsG+VXMdBWcmkXdwNJ6XdbuI1pDpqUvj0diXtUWzyUxn5P1Q28yZt0V6CpH1ZfKi5dg7Il/bkA3aBun5iKgtB8eMB70EYxrT0MxOLMMbNhGLjdCB7LkvPu9uBFoYdPWmSOSehJlBJTfVLd9gFJmA/8nXH8ZBhszrzAw/S2Qvl/DkQM6xROdSlDMdrQ5ZQ+7ALCBXz8A35jetTMoaVl5mW4Bt/gUlD4nEiXnOu0g57XqEQWdIXqNrPSns6voX1K5Fzeigsve5YGWnsHxZG7dbA9YYMQVydDAns602JA0wdiBY07/7W2KX+PAGyIzpnpbAxuMFbhOTM9CSDWQOWz607qAR6V21vPnvsWLSP/FcbYOJJjwIbvLzPlNGGnIVeWxUJ5t9O9aM82wtbsfv7EXRxqockyFH20mGtsPs6G/lD3PWT44pJNvsgnxls8CWJv2ZxLgEsT+xIAUuGmCGo8U8bh5KFidXERhmn/8DsHlDmCX9cb1cwwKqZ7CU6MgyfwCjKfOShHip+PSkIrEIDv9vzsO3vr8ClqdUa30/Mpf2jdWBAw==";
function optimize(glb) {
  const dir = mkdtempSync(join(tmpdir(),"t2a-cloth-"));
  const src = join(dir,"fixture.glb"), out = join(dir,"web.glb");
  try {
    writeFileSync(src,glb);
    execFileSync("gltfpack",["-i",src,"-o",out,"-cc","-kn","-km","-ke"]);
    return readFileSync(out);
  } catch (e) {
    if (e.code !== "ENOENT") throw e;
    return brotliDecompressSync(Buffer.from(packedFixture,"base64"));
  } finally { rmSync(dir,{recursive:true,force:true}); }
}

async function load(bytes, web) {
  const loader = new GLTFLoader().setMeshoptDecoder(MeshoptDecoder);
  loader.register(() => ({name:"GeometryTest", loadMaterial:async () => new MeshBasicMaterial()}));
  const gltf = await loader.parseAsync(bytes.buffer.slice(bytes.byteOffset,bytes.byteOffset+bytes.length),"");
  if (web) assert.ok(gltf.parser.json.bufferViews.some(v => v.extensions?.EXT_meshopt_compression));
  gltf.scene.updateMatrixWorld(true);
  return gltf.scene;
}

function meshFor(scene,name) {
  const node = scene.getObjectByName(name+"_mesh") ?? scene.getObjectByName(name);
  if (node?.isMesh) return node;
  return node?.getObjectByProperty("isMesh",true);
}
function worldPositions(mesh) {
  const p = mesh.geometry.attributes.position;
  return Array.from({length:p.count},(_,i) => new Vector3().fromBufferAttribute(p,i).applyMatrix4(mesh.matrixWorld));
}
function upgradeLegacy(payload,scene,garments) {
  const positions = garments.flatMap(n => worldPositions(meshFor(scene,n)));
  if (!payload) {
    const particles = positions.map(v => v.toArray()).reverse();
    return {particles,restParticles:particles,garmentMeshes:garments,particleCount:particles.length,meshName:"slacks",pins:[0],
      iterations:3, stretchEdges:[[0,1],[1,2]], restEdgeLengths:[0.1,Math.hypot(0.1,0.11,0.015)],colliders:[],clearanceM:0.004,
      vertexToParticle:positions.map((_,i) => i),fabricParams:[0.5,0.2,0.8,0.1]};
  }
  if (payload.restParticles?.length) return payload;
  assert.equal(positions.length,payload.vertexToParticle.length);
  const sums = payload.particles.map(() => new Vector3()), counts = new Uint32Array(payload.particleCount);
  positions.forEach((p,i) => {const id=payload.vertexToParticle[i]; sums[id].add(p); counts[id]++;});
  const restParticles = sums.map((v,i) => { assert.ok(counts[i]); return v.divideScalar(counts[i]).toArray(); });
  payload.stretchEdges.forEach(([a,b],i) => {
    const restLength = sums[a].distanceTo(sums[b]);
    assert.ok(Math.abs(restLength-payload.restEdgeLengths[i]) < 1e-5,"legacy weld ordering disagrees with rest edges");
  });
  return {...payload, garmentMeshes:garments, restParticles};
}

function verify(scene,payload,garments,label,web) {
  const targets = garments.map(n => meshFor(scene,n));
  const unrelated = names.slice(0,2).map(n => meshFor(scene,n)).filter(Boolean);
  if (label === "fixture") assert.equal(unrelated.length,2);
  const before = targets.map(worldPositions), frozen = unrelated.map(worldPositions);
  if (web) for (const mesh of targets) assert.ok(!(mesh.geometry.attributes.position.array instanceof Float32Array));
  const rt = new m.TinyNedoClothRuntime(payload,scene);
  assert.deepEqual(rt.boundMeshes.map(b => b.name).sort(),[...garments].sort());
  assert.deepEqual(new Set(rt.bindings.map(b => b.mesh)),new Set(targets));
  const coverage = new Set(rt.bindings.flatMap(b => [...b.map])).size;
  assert.ok(coverage >= 0.9*payload.particleCount,`${label} coverage ${coverage}/${payload.particleCount}`);
  const pos = rt.step(1/60);
  for (const [j,mesh] of targets.entries()) {
    const attr = mesh.geometry.attributes.position;
    assert.ok(attr.array instanceof Float32Array && !attr.normalized && !attr.isInterleavedBufferAttribute);
    const binding = rt.bindings.find(b => b.mesh === mesh);
    let maxDelta = 0, stepDelta = 0;
    for (const [i,p] of worldPositions(mesh).entries()) {
      const id = binding.map[i];
      assert.ok(p.distanceTo(new Vector3(...pos[id])) < 2e-6,"world/local round trip");
      assert.ok(before[j][i].distanceTo(new Vector3(...payload.restParticles[id])) < 0.00025,"rest correspondence");
      maxDelta = Math.max(maxDelta,p.distanceTo(before[j][i]));
      stepDelta = Math.max(stepDelta,p.distanceTo(new Vector3(...payload.particles[id])));
    }
    assert.ok(Number.isFinite(maxDelta) && maxDelta > 1e-4,`maxDelta ${maxDelta}`);
    assert.ok(Number.isFinite(stepDelta) && stepDelta > 1e-4,`stepDelta ${stepDelta}`);
    console.log(label,web ? "web" : "canonical",garments[j],attr.count,new Set(binding.map).size,`coverage=${coverage}/${payload.particleCount}`,`maxDelta=${maxDelta}`,`stepDelta=${stepDelta}`);
  }
  unrelated.forEach((mesh,i) => assert.deepEqual(worldPositions(mesh),frozen[i]));
}
test("two named legs bind across GLB reindexing, shared geometry and nonuniform scale", async () => {
  const bytes = fixtureGlb(), scene = await load(bytes,false);
  const payload = upgradeLegacy(null,scene,legs);
  const missing = new m.TinyNedoClothRuntime({...payload,garmentMeshes:["no-match"]},scene);
  assert.equal(missing.boundMesh,null);
  verify(scene,payload,legs,"fixture",false);
  verify(await load(optimize(bytes),true),payload,legs,"fixture",true);
});

const passDir = existsSync(join(root,"out/hillclimb/pass5/anime_vanguard/canonical/asset.glb")) ? "out/hillclimb/pass5" : "out/hillclimb/pass4";
for (const name of ["anime_vanguard","anime_swapped","realistic_atelier"]) {
  const dir = join(root,passDir,name);
  const path = join(dir,"canonical/asset.glb");
  if (!existsSync(path)) continue;
  test(`Flagship ${name} canonical and Web geometry`,async () => {
    const garments = name === "anime_vanguard" ? ["asymmetric_pleated_skirt"] : legs;
    const scene = await load(readFileSync(path),false);
    const rawPayload = JSON.parse(readFileSync(join(dir,"physics/tiny_nedo_webgpu.json")));
    const payload = rawPayload.restParticles?.length ? rawPayload : upgradeLegacy(rawPayload,scene,garments);
    verify(scene,payload,garments,name,false);
    const web = [join(dir,"web/asset.glb"),join(dir,"presets/web/asset_web.glb")].find(p => existsSync(p));
    if (web) verify(await load(readFileSync(web),true),payload,garments,name,true);
  });
}

test("normalized attributes, exact distant search, deterministic ties and legacy meshName", () => {
  const geo = new BufferGeometry();
  geo.setAttribute("position",new BufferAttribute(new Uint16Array([0,0,0, 65535,0,0, 0,65535,0]),3,true));
  const mesh = new Mesh(geo);
  mesh.name = " SKIRT_mesh ";
  const particles = [[0.1,0,0],[-0.1,0,0],[1.05,0,0],[0,1,0]];
  const legacy = {meshName:"skirt",garmentMeshes:[],particleCount:4,particles,pins:[]};
  const rt = new m.TinyNedoClothRuntime(legacy,mesh);
  assert.deepEqual([...rt.vertexMap.map],[0,2,3]);
  rt.applyToMesh();
  assert.ok(mesh.geometry.attributes.position.array instanceof Float32Array);
  assert.ok(Math.abs(mesh.geometry.attributes.position.getX(1)-1.05) < 1e-6);
  const mismatch = new m.TinyNedoClothRuntime({...legacy,garmentMeshes:["skirtLong"]},mesh);
  assert.equal(mismatch.boundMesh,null);
});

test("WGSL Jacobi solver uses disjoint storage and only writes the invocation's slot", () => {
  const shader = m.TINY_NEDO_WGSL;
  assert.match(shader,/var<storage, read> pos_read: array<vec4<f32>>/);
  assert.match(shader,/var<storage, read_write> pos_write: array<vec4<f32>>/);
  assert.doesNotMatch(shader,/\bpos_read\[[^;]*?\]\s*=/);
  assert.equal(shader.match(/\bpos_write\b/g).length,1+shader.match(/pos_write\[i\]\s*=/g).length);
  const relax = shader.split("fn relax_constraints")[1].split("@compute")[0];
  assert.match(relax,/pos_read\[edge_neighbors\[k\]\]/);
  assert.match(relax,/edge_offsets\[i\+1u\]/);
  assert.match(relax,/edge_rest_lens\[k\]/);
  assert.match(relax,/pos_write\[i\] = vec4<f32>\(p, src.w\)/);
  assert.doesNotMatch(relax,/\b(?:vel|prevPos|pos)\[/);
});

for (const iterations of [3,4]) test(`CSR and buffer alternation for ${iterations} iterations`, () => {
  const calls = [], allocated = new Set();
  const device = {
    createBuffer({size,usage}) {
      const b = {size,usage,destroy() {assert.ok(allocated.delete(b));}};
      allocated.add(b);
      return b;
    },
    queue: {writeBuffer(b,offset,data) { assert.ok(offset+data.byteLength<=b.size); b.data=data.slice(); },submit() {}},
    createShaderModule({code}) { assert.equal(code,m.TINY_NEDO_WGSL); return {}; },
    createBindGroupLayout({entries}) { return entries.map(e => e.buffer.type); },
    createPipelineLayout(o) { return o; },
    createComputePipeline(o) { return o.compute.entryPoint; },
    createBindGroup({layout,entries}) {
      assert.deepEqual(layout.slice(0,2),["read-only-storage","storage"]);
      return entries.map(e => e.resource.buffer);
    },
    createCommandEncoder() {
      return {finish() {}, beginComputePass() {
        return {setPipeline(name) { this.name=name; }, setBindGroup(index,buffers) { this.buffers=buffers; },
          dispatchWorkgroups(n) { assert.equal(n,1); calls.push(this); }, end() {}};
      }};
    }
  };
  const payload = {particles:[[0,0,0],[1,0,0],[0,2,0]], pins:[1], stretchEdges:[[1,0],[2,1]], restEdgeLengths:[1,2],
    colliders:[], iterations, fabricParams:[1,1,0.9,0.1]};
  const gpu = m.createTinyNedoWebGpuDispatcher(device,payload);
  gpu.dispatch();
  assert.deepEqual(calls.map(c => c.name),["integrate",...Array(iterations).fill("relax_constraints"),"finalize_vel"]);
  const [a,b,,,offsets,neighbors,lengths] = calls[0].buffers;
  assert.notEqual(a,b);
  assert.equal(a,gpu.posBuffer);
  assert.deepEqual([...a.data].filter((_,i) => i%4===3),[1,0,1]);
  assert.deepEqual([...offsets.data],[0,1,3,4]);
  assert.deepEqual([...neighbors.data],[1,0,2,1]);
  assert.deepEqual([...lengths.data],[1,1,2,2]);
  for (const [i,c] of calls.entries()) {
    assert.equal(c.buffers[0],i%2 ? b : a);
    assert.equal(c.buffers[1],i%2 ? a : b);
  }
  gpu.destroy();
  assert.equal(allocated.size,0);
});
