import assert from "node:assert/strict";
import { sandboxEnvironment } from "./sandbox_test_environment.mjs";

const { test, loaded: [vendor] } = await sandboxEnvironment(
  { window: undefined, document: undefined }, [], async () => {
    await import("../../assets/sandbox/vendor.min.js");
    return globalThis.__T2A_VENDOR__;
  },
);

test("shipped vendor executes development JSX in production", () => {
  const { jsxDEV } = vendor["react/jsx-dev-runtime"];
  const element = jsxDEV("mesh", { visible: false }, "part", false);
  assert.ok(vendor.react.isValidElement(element));
  assert.equal(element.key, "part");
  assert.equal(element.props.visible, false);
});

for (const name of ["three", "three/webgpu"]) {
  test(`shipped ${name} loaders preserve instance count and attribute divisor`, () => {
    const ns = vendor[name];
    const geometry = new ns.InstancedBufferGeometry();
    geometry.instanceCount = 4;
    geometry.setAttribute("shade", new ns.InstancedBufferAttribute(new Float32Array([1, 2]), 1, false, 2));
    const mesh = new ns.Mesh(geometry, new ns.MeshBasicMaterial());
    const standalone = new ns.BufferGeometryLoader().parse(geometry.toJSON());
    const nested = new ns.ObjectLoader().parse(mesh.toJSON()).geometry;
    for (const restored of [standalone, nested]) {
      assert.equal(restored.instanceCount, 4);
      assert.equal(restored.attributes.shade.meshPerAttribute, 2);
    }
  });
}
