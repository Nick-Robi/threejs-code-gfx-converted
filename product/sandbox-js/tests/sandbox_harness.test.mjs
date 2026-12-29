import assert from "node:assert/strict";
import { sandboxEnvironment } from "./sandbox_test_environment.mjs";
import { LoadingManager } from "three";

let now = 0;
const { test, loaded: [{ installHarness }] } = await sandboxEnvironment({
  window: { setTimeout(fn, delay) { now += Math.max(1, delay); queueMicrotask(fn); } },
  MutationObserver: class { observe() {} },
  __T2A_VENDOR__: { three: {}, "three/webgpu": {} },
  performance: { now: () => now },
}, ["harness"]);

function install(config = {}) {
  now = 0;
  const random = Math.random, dateNow = Date.now;
  globalThis.performance = { now: () => now };
  try {
    const h = installHarness({ timeoutMs: 40, quietWindowMs: 0, settleFrames: 2, ...config });
    h.scene = {};
    return h;
  } finally {
    Math.random = random;
    Date.now = dateNow;
  }
}

test("load errors notify once and only itemEnd completes a pending load", () => {
  const h = install(), errors = [];
  const manager = new LoadingManager(undefined, undefined, url => errors.push(url));
  h.attachLoadingManager(manager);
  h.attachLoadingManager(manager);
  manager.itemStart("a");
  manager.itemStart("b");
  manager.itemError("a");
  manager.itemEnd("a");
  assert.deepEqual(errors, ["a"]);
  assert.equal(h.loadingManagerPending, 1);
  manager.itemEnd("b");
  assert.equal(h.loadingManagerPending, 0);
});

test("virtual frames respect cancellation, defer new work and deliver all registered callbacks", () => {
  const h = install(), calls = [];
  window.requestAnimationFrame(() => {
    window.cancelAnimationFrame(cancel);
    window.requestAnimationFrame(() => calls.push("next"));
  });
  const cancel = window.requestAnimationFrame(() => calls.push("canceled"));
  for (let i = 0; i < 257; i++) window.requestAnimationFrame(() => calls.push(i));
  h.stepVirtualFrame(1);
  assert.deepEqual(calls, Array.from({ length: 257 }, (_, i) => i));
  h.stepVirtualFrame(1);
  assert.equal(calls.at(-1), "next");
});

test("freeze deadlines reject incomplete frames and outstanding loads", async () => {
  const h = install();
  h.loadingManagerPending = 1;
  await assert.rejects(h.finishReadyAndFreeze(), /timed out.*loading=1/i);
  const late = install({ freezeFrameIndex: 10 });
  late.userUpdateFn = () => { now += 15; };
  await assert.rejects(late.finishReadyAndFreeze(), /timed out.*frames=3\/10/i);
});

test("freeze checks loads started during settlement and accepts a quiet scene", async () => {
  const h = install();
  h.userUpdateFn = () => { if (h.steppedFrames === 2) h.suspensePendingCount++; };
  await assert.rejects(h.finishReadyAndFreeze(), /timed out.*suspense=1/i);
  const valid = install({ freezeFrameIndex: 2 });
  await valid.finishReadyAndFreeze();
  assert.deepEqual(await valid.readyPromise, { ok: true });
  assert.equal(valid.steppedFrames, 4);
});
