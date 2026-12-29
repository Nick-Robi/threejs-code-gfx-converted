import assert from "node:assert/strict";
import { sandboxEnvironment } from "./sandbox_test_environment.mjs";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const result = await build({
  entryPoints: [fileURLToPath(new URL("../src/vendor.mjs", import.meta.url))],
  bundle: true,
  write: false,
  format: "esm",
  platform: "browser",
  target: "es2022",
  define: { "import.meta.url": JSON.stringify(import.meta.url), "process.env.NODE_ENV": '"production"' },
});
const vendorUrl = "data:text/javascript;base64," + Buffer.from(result.outputFiles[0].contents).toString("base64");
const { test, loaded: [{ VENDOR }] } = await sandboxEnvironment({ window: undefined, document: undefined }, [], () => import(vendorUrl));

test("production registry accepts precompiled dev JSX with a key and static children", () => {
  const { jsxDEV, Fragment } = VENDOR["react/jsx-dev-runtime"];
  const element = jsxDEV("mesh", { name: "pose" }, "key", false, undefined, this);
  assert.ok(VENDOR.react.isValidElement(element));
  assert.equal(element.key, "key");
  assert.equal(element.props.name, "pose");
  assert.equal(jsxDEV(Fragment, { children: [element] }, undefined, true).props.children[0], element);
});

test("Canvas keeps renderer and factory identity on either backend and defaults plain options", () => {
  const { Canvas } = VENDOR["@react-three/fiber"];
  class Renderer { render() { return this; } }
  const renderer = new Renderer();
  const factory = () => renderer;
  for (const preferredBackend of ["webgl2", "webgpu-tsl"]) {
    globalThis.__T2A_HARNESS__ = { config: { preferredBackend } };
    try {
      assert.equal(Canvas({ gl: factory }).props.gl, factory);
      const options = Canvas({ gl: { alpha: true } }).props.gl;
      if (preferredBackend === "webgl2") assert.equal(options.preserveDrawingBuffer, true);
      else assert.equal(typeof options, "function");
      const canvas = Canvas({ gl: renderer });
      assert.equal(canvas.props.gl, renderer);
      assert.equal(canvas.props.gl.render(), renderer);
      assert.equal(canvas.props.frameloop, "never");
    } finally {
      delete globalThis.__T2A_HARNESS__;
    }
  }
});

test("Drei helpers are wrapped while ordinary exports remain available", () => {
  const drei = VENDOR["@react-three/drei"];
  for (const name of ["Environment", "TransformControls"]) assert.equal(drei[name].displayName, "T2aStudio_" + name);
  assert.ok(drei.Box);
});
