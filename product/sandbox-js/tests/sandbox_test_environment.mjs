import { registerHooks } from "node:module";
import { test as nativeTest } from "node:test";

let sequence = 0;

export async function sandboxEnvironment(globals, modules, loadVendor) {
  const env = {
    HTMLCanvasElement: class {}, window: { setTimeout }, document: {}, navigator: {},
    __T2A_HARNESS__: undefined, __T2A_RUST_BRIDGE__: undefined, __T2A_VENDOR__: undefined,
    __THREE_DEVTOOLS__: undefined, __T2A_VENDOR_GET_BLOB_MAP__: undefined, ...globals,
  };
  if (modules.includes("motion_capture") && !env.document.createElement) {
    env.document = {
      ...env.document,
      createElement(tag) {
        if (tag !== "canvas") throw new Error("Unexpected motion test element " + tag);
        return { getContext(type) {
          if (type !== "webgl2") throw new Error("Unexpected motion test context " + type);
          return null;
        } };
      },
    };
  }
  async function run(action) {
    const saved = new Map();
    try {
      for (const [key, value] of Object.entries(env)) {
        saved.set(key, Object.getOwnPropertyDescriptor(globalThis, key));
        Object.defineProperty(globalThis, key, { configurable: true, writable: true, value });
      }
      return await action();
    } finally {
      for (const [key, descriptor] of saved) {
        if (descriptor) Object.defineProperty(globalThis, key, descriptor);
        else delete globalThis[key];
      }
    }
  }
  const suffix = "?sandbox-test-" + sequence++;
  const hooks = registerHooks({
    resolve(specifier, context, next) {
      const resolved = next(specifier, context);
      if (context.parentURL?.endsWith(suffix) && specifier.startsWith("./")) resolved.url += suffix;
      return resolved;
    },
  });
  try {
    const loaded = await run(async () => {
      if (loadVendor) return [await loadVendor()];
      const exports = await Promise.all(modules.map(name => import("../src/" + name + ".mjs" + suffix)));
      env.__T2A_RUST_BRIDGE__ = globalThis.__T2A_RUST_BRIDGE__;
      return exports;
    });
    const test = (name, fn) => nativeTest(name, t => run(() => fn(t)));
    return { test, loaded };
  } finally {
    hooks.deregister();
  }
}
