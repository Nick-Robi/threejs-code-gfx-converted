import assert from "node:assert/strict";
import test from "node:test";
import { checkedSnapshots, evaluateSnapshots, optimizeBytes } from "./sandbox_webgpu_checks.mjs";

test("only missing gltfpack uses the packed fallback", () => {
  const io = { writeFileSync() {}, execFileSync() {}, readFileSync() { return "output"; } };
  const run = hooks => optimizeBytes("in", "out", "bytes", () => "fallback", { ...io, ...hooks });
  const missing = path => () => { throw Object.assign(new Error("missing " + path), { code: "ENOENT", path }); };
  assert.equal(run({}), "output");
  assert.equal(run({ execFileSync: missing("gltfpack") }), "fallback");
  assert.throws(() => run({ writeFileSync: missing("in") }), /missing in/);
  assert.throws(() => run({ readFileSync: missing("out") }), /missing out/);
});

test("hardware checks need both complete snapshots and a successful response", async () => {
  const payload = { 1: [[0, 1, 2]], 10: [[1, 2, 3]] };
  const message = value => ({ id: 1, result: { result: { value } } });
  assert.equal(checkedSnapshots(message(payload), 1), payload);
  assert.throws(() => checkedSnapshots({ error: { message: "failed" } }, 1), /failed/);
  for (const value of [undefined, {}, { 1: payload[1] }, { ...payload, 10: [[0, 1, NaN]] }]) {
    assert.throws(() => checkedSnapshots(message(value), 1), /Incomplete/);
  }
  assert.throws(() => checkedSnapshots(message(payload), 2), /Incomplete/);
  for (const outcome of ["success", "close", "abort", "error"]) {
    const controller = new AbortController();
    const socket = new EventTarget();
    let closed = 0;
    socket.close = () => { closed++; };
    const result = evaluateSnapshots(socket, "sample", 1, controller.signal);
    if (outcome === "success") {
      socket.dispatchEvent(new MessageEvent("message", { data: JSON.stringify(message(payload)) }));
      assert.deepEqual(await result, payload);
    } else {
      if (outcome === "abort") controller.abort(new Error("deadline"));
      else socket.dispatchEvent(new Event(outcome));
      await assert.rejects(result, /deadline|CDP socket/);
    }
    assert.equal(closed, 1);
  }
});
