import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { brotliDecompressSync } from "node:zlib";
import { MeshBVH } from "three-mesh-bvh";
import { BufferAttribute, BufferGeometry, Matrix4, Mesh, MeshBasicMaterial, Vector3 } from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import { MeshoptDecoder } from "three/addons/libs/meshopt_decoder.module.js";

const root = fileURLToPath(new URL("../../../", import.meta.url));
const embedded = process.argv[1]?.replace(/\\/g, "/").endsWith("web_nedo_runtime.test.mjs") && !process.argv[2]?.endsWith(".test.mjs") ? process.argv[2] : null;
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
function fixturePayload(scene) {
  const positions = legs.flatMap(n => worldPositions(meshFor(scene,n))).reverse(), edges = new Map();
  for (const [j,leg] of legs.entries()) {
    const ids = meshFor(scene,leg).geometry.index.array;
    for (let k=0;k<ids.length;k++) {
      const next = k%3 === 2 ? k-2 : k+1, offset = positions.length-1-j*6;
      const edge = [offset-ids[k],offset-ids[next]].sort((a,b) => a-b);
      edges.set(edge.join(),edge);
    }
  }
  const particles = positions.map(v => v.toArray()), stretchEdges = [...edges.values()];
  return {particles,restParticles:particles,garmentMeshes:legs,particleCount:particles.length,meshName:"slacks",pins:[0,1,6,7],
    iterations:3,stretchEdges,restEdgeLengths:stretchEdges.map(([a,b]) => positions[a].distanceTo(positions[b])),
    colliders:[],clearanceM:0.004,vertexToParticle:positions.map((_,i) => i),fabricParams:[0.5,0.2,0.8,0.1]};
}
function worldGeometry(mesh) {
  const geo = new BufferGeometry(), points = worldPositions(mesh);
  geo.setFromPoints(points);
  if (mesh.geometry.index) geo.setIndex(mesh.geometry.index.clone());
  return geo;
}
function intersectingPairs(targets, obstacles) {
  const pairs = [], identity = new Matrix4();
  const geometry = obstacles.map(mesh => {
    const geo = worldGeometry(mesh);
    geo.boundsTree = new MeshBVH(geo);
    return geo;
  });
  for (const mesh of targets) {
    const tree = new MeshBVH(worldGeometry(mesh));
    for (const [i,geo] of geometry.entries()) if (tree.intersectsGeometry(geo,identity)) pairs.push([mesh.name,obstacles[i].name]);
  }
  return pairs;
}
function verify(scene,payload,garments,label,web,runtime=m,snapshots=null) {
  const targets = garments.map(n => meshFor(scene,n)), obstacles = [];
  scene.traverse(node => { if (node.isMesh && !targets.includes(node)) obstacles.push(node); });
  assert.ok(obstacles.length > 0);
  if (label === "fixture") assert.equal(obstacles.length,2);
  const before = targets.map(worldPositions), frozen = obstacles.map(worldPositions);
  if (web) for (const mesh of targets) assert.ok(!(mesh.geometry.attributes.position.array instanceof Float32Array));
  const rt = new runtime.TinyNedoClothRuntime(payload,scene);
  assert.deepEqual(rt.boundMeshes.map(b => b.name).sort(),[...garments].sort());
  assert.deepEqual(new Set(rt.bindings.map(b => b.mesh)),new Set(targets));
  const bindings = rt.bindings, coverage = new Set(bindings.flatMap(b => [...b.map])).size;
  assert.equal(coverage,payload.particleCount);
  assert.equal(payload.particles.length,payload.particleCount);
  const state = payload.particles.map(p => new Vector3(...p)), limit = Math.min(0.002,payload.clearanceM*0.5);
  for (const step of [1,10]) {
    if (snapshots) { rt.pos = snapshots[step]; rt.applyToMesh(); }
    else for (let i=step === 1 ? 0 : 1; i<step; i++) rt.step(1/60);
    assert.ok(rt.bindings === bindings,"cloth was rebound to moving vertices");
    const points = rt.pos.map(p => new Vector3(...p));
    for (const id of payload.pins) assert.ok(points[id].distanceTo(state[id]) < 1e-7,"pin moved");
    const strain = payload.stretchEdges.map(([a,b],e) => Math.abs(points[a].distanceTo(points[b])/payload.restEdgeLengths[e]-1));
    const mean = strain.reduce((sum,x) => sum+x,0)/strain.length, peak = Math.max(...strain);
    const pairs = intersectingPairs(targets,obstacles);
    const delta = Math.max(...points.map((v,i) => v.distanceTo(state[i])));
    console.log(label,web ? "web" : "canonical",snapshots ? "WGSL" : "CPU",{step,coverage,delta,mean,peak,pairs:pairs.length,checked:targets.length*obstacles.length});
    assert.deepEqual(pairs,[]);
    assert.ok(mean < 0.01 && peak < 0.035,`stretch mean=${mean} max=${peak}`);
    assert.ok(delta <= limit+1e-7,`excursion ${delta} exceeds ${limit}`);
    for (const [j,mesh] of targets.entries()) {
      const attr = mesh.geometry.attributes.position;
      assert.ok(attr.array instanceof Float32Array && !attr.normalized && !attr.isInterleavedBufferAttribute);
      const binding = rt.bindings.find(b => b.mesh === mesh);
      let maxDelta = 0, stepDelta = 0;
      for (const [i,p] of worldPositions(mesh).entries()) {
        const id = binding.map[i];
        assert.ok(p.distanceTo(points[id]) < 2e-6,"world/local round trip");
        assert.ok(before[j][i].distanceTo(new Vector3(...payload.restParticles[id])) < 0.00025,"rest correspondence");
        maxDelta = Math.max(maxDelta,p.distanceTo(before[j][i]));
        stepDelta = Math.max(stepDelta,p.distanceTo(state[id]));
      }
      assert.ok(Number.isFinite(maxDelta) && maxDelta > 1e-4,`maxDelta ${maxDelta}`);
      assert.ok(stepDelta >= 0.0003 && stepDelta <= limit+2e-6,`stepDelta ${stepDelta}`);
    }
    obstacles.forEach((mesh,i) => assert.deepEqual(worldPositions(mesh),frozen[i]));
  }
}
test("two named legs bind across GLB reindexing, shared geometry and nonuniform scale", async () => {
  const bytes = fixtureGlb(), scene = await load(bytes,false);
  const payload = fixturePayload(scene);
  const missing = new m.TinyNedoClothRuntime({...payload,garmentMeshes:["no-match"]},scene);
  assert.equal(missing.boundMesh,null);
  const packed = optimize(bytes);
  verify(scene,payload,legs,"fixture",false);
  verify(await load(packed,true),payload,legs,"fixture",true);
  const src = "export const T2A_PHYSICS_IR={wind:[0.1,0,0]}, T2A_TINY_NEDO_PAYLOAD="+JSON.stringify(payload)+";"+code;
  const snapshots = await gpuSnapshots(Buffer.from(src));
  if (snapshots) {
    verify(await load(bytes,false),payload,legs,"fixture",false,m,snapshots);
    verify(await load(packed,true),payload,legs,"fixture",true,m,snapshots);
  }
});

test("BVH detects a single crossing triangle and excludes a separated neighbor", async () => {
  const scene = await load(fixtureGlb(),false), targets = legs.map(name => meshFor(scene,name));
  const triangle = new Mesh(new BufferGeometry().setFromPoints([
    new Vector3(-0.05,0.36,0.03),new Vector3(-0.05,0.36,0.13),new Vector3(-0.05,0.45,0.08)
  ]));
  triangle.name = "belt";
  assert.deepEqual(intersectingPairs(targets,[triangle,meshFor(scene,"Yoke")]),[[targets[0].name,"belt"]]);
  triangle.position.z = 0.2; triangle.updateMatrixWorld();
  assert.deepEqual(intersectingPairs(targets,[triangle]),[]);
});
test("anchors tolerate repeated wind reversals with reduced clearance",async () => {
  const payload = {...fixturePayload(await load(fixtureGlb(),false)),clearanceM:0.001};
  const rt = new m.TinyNedoClothRuntime(payload);
  const before = structuredClone(payload.particles);
  for (let step=0;step<100;step++) {
    const direction = step%2 ? 1 : -1;
    const pos = rt.step(1/60,[0,0,direction*100]);
    for (const [i,p] of pos.entries()) {
      const d = new Vector3(...p).sub(new Vector3(...before[i]));
      assert.ok(d.length() <= 0.0005);
      if (payload.pins.includes(i)) assert.equal(d.length(),0);
    }
    assert.ok((pos[4][2]-before[4][2])*direction > 0.0003);
  }
  assert.deepEqual(payload.particles,before);
  assert.deepEqual(rt.anchorPos,before);
});

function findChromium() {
  const cands = [process.env.T2A_CHROME_PATH, process.env.CHROME_PATH].filter(Boolean);
  for (const base of [join(process.env.LOCALAPPDATA ?? "", "ms-playwright"), join(process.env.HOME ?? "", ".cache/ms-playwright")]) {
    if (!existsSync(base)) continue;
    for (const d of readdirSync(base).filter(n => n.startsWith("chromium-")).sort().reverse())
      for (const rel of ["chrome-win64/chrome.exe", "chrome-win/chrome.exe", "chrome-linux/chrome"]) cands.push(join(base, d, rel));
  }
  cands.push("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe", "/usr/bin/chromium", "/usr/bin/google-chrome");
  const hit = cands.find(p => existsSync(p));
  if (!hit) throw new Error("No Chromium binary found; set T2A_CHROME_PATH");
  return hit;
}
async function gpuSnapshots(moduleBytes) {
  if (!process.env.T2A_TEST_WEBGPU) return null;
  const profile = mkdtempSync(join(tmpdir(), "t2a-wgpu-"));
  const srv = createServer((req, res) => { res.writeHead(200, { "content-type": "text/html" }); res.end("<!doctype html><title>t2a</title>"); });
  await new Promise(r => srv.listen(0, "127.0.0.1", r));
  const baseUrl = `http://127.0.0.1:${srv.address().port}/`;
  const exe = findChromium();
  const args = ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--disable-gpu-sandbox", "--enable-unsafe-webgpu", "--ignore-gpu-blocklist"];
  if (exe.toLowerCase().includes("ms-playwright")) args.push("--no-sandbox");
  const proc = spawn(exe, [...args, baseUrl], { stdio: ["ignore", "ignore", "pipe"] });
  try {
    const port = await new Promise((resolve, reject) => {
      let buf = "";
      proc.stderr.on("data", c => { buf += c; const m = buf.match(/DevTools listening on ws:\/\/127\.0\.0\.1:(\d+)\//); if (m) resolve(m[1]); });
      proc.once("exit", code => reject(new Error(`Chromium exited (${code}): ${buf.slice(-400)}`)));
    });
    let wsUrl = null;
    for (let i = 0; i < 60 && !wsUrl; i++) {
      const list = await fetch(`http://127.0.0.1:${port}/json/list`).then(r => r.json()).catch(() => []);
      wsUrl = list.find(t => t.type === "page" && t.title === "t2a" && t.url.startsWith(baseUrl))?.webSocketDebuggerUrl ?? null;
      if (!wsUrl) await new Promise(r => setTimeout(r, 100));
    }
    if (!wsUrl) throw new Error("CDP page target did not open");
    const expr = `(async () => {
      const runtime = await import("data:text/javascript;base64,${moduleBytes.toString("base64")}"), adapter = await navigator.gpu.requestAdapter({powerPreference:"high-performance"});
      if (!adapter || adapter.info.isFallbackAdapter) throw new Error("Hardware WebGPU adapter required");
      const device = await adapter.requestDevice(), payload = runtime.T2A_TINY_NEDO_PAYLOAD; device.pushErrorScope("validation");
      const gpu = runtime.createTinyNedoWebGpuDispatcher(device), size = payload.particles.length*16;
      const readback = device.createBuffer({size,usage:GPUBufferUsage.COPY_DST | GPUBufferUsage.MAP_READ});
      const result = {adapter:[adapter.info.vendor,adapter.info.architecture,adapter.info.description]};
      for (let step=1;step<=10;step++) {
        gpu.dispatch(1/60); if (step !== 1 && step !== 10) continue;
        const enc = device.createCommandEncoder(); enc.copyBufferToBuffer(gpu.posBuffer,0,readback,0,size); device.queue.submit([enc.finish()]);
        await readback.mapAsync(GPUMapMode.READ); const data = new Float32Array(readback.getMappedRange());
        result[step] = payload.particles.map((_,i) => Array.from(data.subarray(4*i,4*i+3))); readback.unmap();
      }
      const error = await device.popErrorScope(); if (error) throw new Error(error.message);
      readback.destroy(); gpu.destroy(); device.destroy(); return result;
    })()`;
    return await new Promise((resolve, reject) => {
      const ws = new WebSocket(wsUrl);
      ws.addEventListener("open", () => ws.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression: expr, awaitPromise: true, returnByValue: true } })));
      ws.addEventListener("message", ev => {
        const msg = JSON.parse(ev.data); if (msg.id !== 1) return; ws.close();
        if (msg.result?.exceptionDetails) reject(new Error(msg.result.exceptionDetails.exception?.description ?? msg.result.exceptionDetails.text));
        else resolve(msg.result?.result?.value);
      });
      ws.addEventListener("error", reject);
    });
  } finally {
    const exited = new Promise(r => { proc.once("exit", r); setTimeout(r, 1500); });
    proc.kill(); srv.closeAllConnections(); srv.close(); await exited;
    try { rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 80 }); } catch {}
  }
}
for (const pass of ["pass5","pass6"]) {
  const passDir = join(root,"out/hillclimb",pass);
  if (embedded || !existsSync(passDir)) continue;
  for (const name of ["anime_vanguard","anime_swapped","realistic_atelier"]) {
    test(`${pass} ${name} canonical and Web geometry`,async t => {
      const dir = join(passDir,name), temp = mkdtempSync(join(tmpdir(),"t2a-web-"));
      t.after(() => rmSync(temp,{recursive:true,force:true}));
      execFileSync("cargo",["run","--locked","--offline","-p","t2a-cli","--","flagship","--spec-json",join(dir,"spec.json"),
        "--targets","canonical-glb","--res","512","--capture-res","256","--no-vrm","--no-turnaround","--out",temp],{cwd:root});
      const modulePath = join(temp,"physics-packs/t2a_tiny_nedo_runtime.mjs"), runtime = await import(pathToFileURL(modulePath).href);
      const payload = runtime.T2A_TINY_NEDO_PAYLOAD, skirt = name === "anime_vanguard";
      assert.deepEqual(payload,JSON.parse(readFileSync(join(temp,"physics/tiny_nedo_webgpu.json"))));
      assert.equal(payload.particleCount,skirt ? 1408 : 1680);
      assert.deepEqual(payload.garmentMeshes,skirt ? ["asymmetric_pleated_skirt"] : legs);
      const snapshots = await gpuSnapshots(readFileSync(modulePath));
      if (snapshots) console.log("WebGPU adapter",snapshots.adapter);
      for (const [path,web] of [["canonical/asset.glb",false],["presets/web/asset_web.glb",true]]) {
        const bytes = readFileSync(join(dir,path));
        verify(await load(bytes,web),payload,payload.garmentMeshes,name,web,runtime);
        if (snapshots) verify(await load(bytes,web),payload,payload.garmentMeshes,name,web,runtime,snapshots);
      }
    });
  }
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
  assert.match(relax,/let j = edge_neighbors\[k\]; let other = pos_read\[j\]/);
  assert.match(relax,/edge_offsets\[i\+1u\]/);
  assert.match(relax,/edge_rest_lens\[k\]/);
  assert.match(relax,/pos_write\[i\] = vec4<f32>\(p, src.w\)/);
  assert.doesNotMatch(relax,/\b(?:vel|prevPos|pos)\[/);
});

for (const iterations of [3,4,49,50]) test(`CSR and buffer alternation for ${iterations} iterations`, () => {
  const calls = [], allocated = new Set();
  const device = {
    createBuffer({size,usage}) { const b = {size,usage,destroy() {assert.ok(allocated.delete(b));}}; allocated.add(b); return b; },
    queue: {writeBuffer(b,offset,data) { assert.ok(offset+data.byteLength<=b.size); b.data=data.slice(); },submit() {}},
    createShaderModule({code}) { assert.equal(code,m.TINY_NEDO_WGSL); return {}; },
    createBindGroupLayout({entries}) { return entries.map(e => e.buffer.type); },
    createPipelineLayout(o) { return o; }, createComputePipeline(o) { return o.compute.entryPoint; },
    createBindGroup({layout,entries}) {
      const read = "read-only-storage";
      assert.deepEqual(layout,[read,"storage","storage","storage",read,read,"storage","uniform","uniform",read]);
      assert.equal(entries.length,10); return entries.map(e => e.resource.buffer);
    },
    createCommandEncoder() {
      return {finish() {}, beginComputePass() {
        return {setPipeline(name) { this.name=name; }, setBindGroup(index,buffers) { this.buffers=buffers; },
          dispatchWorkgroups(n) { assert.equal(n,1); calls.push(this); }, end() {}};
      }};
    }
  };
  const payload = {particles:[[0,0,0],[1,0,0],[0,2,0]], pins:[1], stretchEdges:[[1,0],[2,1]], restEdgeLengths:[1,2], colliders:[], iterations, fabricParams:[1,1,0.9,0.1]};
  const gpu = m.createTinyNedoWebGpuDispatcher(device,payload); gpu.dispatch();
  const relaxations = 2*Math.ceil(Math.max(48,iterations)/2);
  const substep = ["integrate",...Array(relaxations).fill("relax_constraints"),"finalize_vel"];
  assert.deepEqual(calls.map(c => c.name),[...substep,...substep]);
  assert.equal(calls.at(-1).buffers[1],gpu.posBuffer);
  const [a,b,,,offsets,neighbors,lengths,,uniforms,anchor] = calls[0].buffers;
  assert.notEqual(a,anchor); assert.notEqual(b,anchor); assert.deepEqual(anchor.data,a.data);
  assert.ok(Math.abs(uniforms.data[0]-1/120)<1e-8); assert.notEqual(a,b); assert.equal(a,gpu.posBuffer);
  assert.deepEqual([...a.data].filter((_,i) => i%4===3),[1,0,1]);
  assert.deepEqual([...offsets.data],[0,1,3,4]); assert.deepEqual([...neighbors.data],[1,0,2,1]); assert.deepEqual([...lengths.data],[1,0,1,0,2,0,2,0]);
  for (const [i,c] of calls.entries()) { assert.equal(c.buffers[0],i%2 ? b : a); assert.equal(c.buffers[1],i%2 ? a : b); }
  gpu.destroy(); assert.equal(allocated.size,0);
});
