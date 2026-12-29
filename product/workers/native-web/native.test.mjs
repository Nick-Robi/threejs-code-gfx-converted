import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { once } from "node:events";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { pathToFileURL } from "node:url";
import { gunzipSync } from "node:zlib";

const pack = join(import.meta.dirname, "pack.mjs");
const identity = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
function fixture(t) {
  const dir = mkdtempSync(join(tmpdir(), "t2a-native-"));
  t.after(() => rmSync(dir, { recursive: true, force: true, maxRetries: 8 }));
  mkdirSync(join(dir, "data"));
  function store(value) {
    const shader = typeof value === "string";
    const bytes = Buffer.from(shader ? value : value.buffer);
    const file = "data/" + createHash("sha256").update(bytes).digest("hex") + (shader ? ".wgsl" : ".bin");
    writeFileSync(join(dir, file), bytes);
    return file;
  }
  const textures = ["rg16float", "rgba16float"].map((format, id) => ({
    id, format, width: 2, height: 2, srgb: false, wrapS: "repeat", wrapT: "repeat",
    min: "linear", mag: "linear", mipmap: "linear", anisotropy: 1,
    data: store(new Uint16Array(Array(4).fill(id ? [0, 0x3800, 0, 0x3c00] : [0x3400, 0]).flat())),
  }));
  const positions = [-0.45, 0.45].map(x => store(new Float32Array([x - 0.3,-0.6,0.5, x + 0.3,-0.6,0.5, x,0.6,0.5])));
  const draws = textures.map(({ id }) => ({
    id: "d" + id, name: "test " + id, component: "m" + id, world: [identity, identity], vertexCount: 3,
    vs: store("@vertex fn main(@location(0) p: vec3f) -> @builtin(position) vec4f { return vec4f(p,1.0); }"),
    fs: store(`@group(0) @binding(0) var tex: texture_2d<f32>;
      @group(0) @binding(1) var s: sampler;
      @fragment fn main() -> @location(0) vec4f { return textureSampleLevel(tex,s,vec2f(0.5),1.0); }`),
    indices: store(new Uint32Array([0,1,2])),
    attributes: [{ name: "position", location: 0, width: 3, data: positions }],
    bindings: ["texture", "sampler"].map((kind, binding) => ({ group: 0, kind, binding, texture: id, visibility: 2 })),
    cull: "none", frontFace: "ccw", transparent: false, depthTest: false, depthWrite: false,
  }));
  const scene = { version: 1, times: [0, 1], looped: false, orders: [[0, 1], [1, 0]], textures, draws };
  writeFileSync(join(dir, "material.json"), JSON.stringify(scene));
  return { dir, scene, output: join(dir, "Native-Preview.html") };
}

test("offline packer embeds only referenced content and rejects changed bytes", t => {
  const { dir, scene, output } = fixture(t);
  execFileSync(process.execPath, [pack, dir]);
  const html = readFileSync(output, "utf8");
  assert.doesNotMatch(html, /<script src=/);
  const entries = [...html.matchAll(/data-file="([^"]+)">([A-Za-z0-9+/=]+)<\/script>/g)];
  assert.equal(entries.length, 8);
  for (const [, path, encoded] of entries) assert.deepEqual(gunzipSync(Buffer.from(encoded, "base64")), readFileSync(join(dir, path)));
  writeFileSync(join(dir, scene.draws[0].fs), "invalid");
  assert.throws(() => execFileSync(process.execPath, [pack, dir], { stdio: "pipe" }), /Content hash mismatch/);
  assert.equal(readFileSync(output, "utf8"), html);
  execFileSync(process.execPath, [pack, "--viewer", dir]);
  assert.doesNotMatch(readFileSync(join(dir, "Native-Viewer.html"), "utf8"), /<script src=|data-file="/);
});

async function evaluatePage(file, profile, expression) {
  const exe = [process.env.T2A_CHROME_PATH, process.env.CHROME_PATH,
    "C:/Program Files/Google/Chrome/Application/chrome.exe", "/usr/bin/chromium", "/usr/bin/google-chrome"].find(p => p && existsSync(p));
  assert.ok(exe, "Set T2A_CHROME_PATH to a Chromium executable");
  const url = pathToFileURL(file).href + "?capture=1";
  const proc = spawn(exe, ["--headless=new", "--remote-debugging-port=0", "--enable-unsafe-webgpu",
    "--user-data-dir=" + profile, "--disable-background-networking", "--no-first-run", url], { stdio: ["ignore", "ignore", "pipe"] });
  const signal = AbortSignal.timeout(60000);
  let ws;
  try {
    const endpoint = await new Promise((resolve, reject) => {
      signal.addEventListener("abort", () => reject(signal.reason), { once: true });
      proc.once("error", reject);
      let log = "";
      proc.stderr.on("data", data => {
        log += data;
        const match = log.match(/DevTools listening on ws:\/\/(127\.0\.0\.1:\d+)\//);
        if (match) resolve("http://" + match[1] + "/json/list");
      });
      proc.once("exit", code => reject(Error("Chromium exited " + code + " " + log.slice(-300))));
    });
    while (!ws) {
      const pages = await (await fetch(endpoint, { signal })).json();
      const page = pages.find(p => p.type === "page" && p.url === url);
      if (page) ws = new WebSocket(page.webSocketDebuggerUrl);
      else await new Promise(resolve => setTimeout(resolve, 75));
    }
    await once(ws, "open", { signal });
    const response = once(ws, "message", { signal });
    ws.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression, returnByValue: true, awaitPromise: true } }));
    const result = JSON.parse((await response)[0].data);
    assert.equal(result.error, undefined);
    assert.equal(result.result.exceptionDetails?.exception?.description, undefined);
    return result.result.result.value;
  } finally {
    ws?.close();
    if (proc.pid && proc.exitCode === null) {
      const ended = once(proc, "exit", { signal: AbortSignal.timeout(2500) });
      proc.kill();
      await ended;
    }
  }
}

test("native GPU interpolates positions and obeys sample draw order and half-float mips",
  { skip: !process.env.T2A_TEST_WEBGPU }, async t => {
    const { dir, output } = fixture(t);
    execFileSync(process.execPath, [pack, dir]);
    const samples = await evaluatePage(output, join(dir, "profile"), `(async () => {
      while (!window.nativePlayer && !window.nativeError) await new Promise(ok => setTimeout(ok, 40));
      if (window.nativeError) throw Error(window.nativeError);
      const sample = (t,x) => [...nativePlayer.capture(t, true).getContext("2d").getImageData(x, 675, 1, 1).data];
      const values = [sample(0, 297), sample(0, 540), sample(0.5, 540), sample(1, 783)];
      nativePlayer.component("m1");
      values.push(sample(1, 783));
      nativePlayer.destroy();
      return values;
    })()`);
    const red = [137, 0, 0, 255], green = [0, 188, 0, 255];
    assert.deepEqual(samples, [green, [0,0,0,0], red, red, green]);
  });
