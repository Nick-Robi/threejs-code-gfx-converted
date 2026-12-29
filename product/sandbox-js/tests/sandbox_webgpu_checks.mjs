import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";

export function optimizeBytes(src, out, bytes, fallback, io = { writeFileSync, execFileSync, readFileSync }) {
  io.writeFileSync(src, bytes);
  try {
    io.execFileSync("gltfpack", ["-i", src, "-o", out, "-cc", "-kn", "-km", "-ke"]);
  } catch (error) {
    if (error.code === "ENOENT" && error.path === "gltfpack") return fallback();
    throw error;
  }
  return io.readFileSync(out);
}

export function checkedSnapshots(message, count) {
  if (message.error) throw new Error(message.error.message || "CDP evaluation failed");
  const exception = message.result?.exceptionDetails;
  if (exception) throw new Error(exception.exception?.description ?? exception.text);
  const value = message.result?.result?.value;
  for (const step of [1, 10]) {
    const points = value?.[step];
    if (!Array.isArray(points) || points.length !== count || !points.length ||
        !points.every(p => Array.isArray(p) && p.length === 3 && p.every(Number.isFinite))) {
      throw new Error("Incomplete WebGPU snapshot at step " + step);
    }
  }
  return value;
}

export async function evaluateSnapshots(socket, expression, count, signal) {
  try {
    return await new Promise((resolve, reject) => {
      signal.throwIfAborted();
      signal.addEventListener("abort", () => reject(signal.reason), { once: true });
      socket.addEventListener("open", () => {
        try {
          socket.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression, awaitPromise: true, returnByValue: true } }));
        } catch (error) { reject(error); }
      });
      socket.addEventListener("message", event => {
        try {
          const message = JSON.parse(event.data);
          if (message.id === 1) resolve(checkedSnapshots(message, count));
        } catch (error) { reject(error); }
      });
      socket.addEventListener("error", () => reject(new Error("CDP socket error")));
      socket.addEventListener("close", () => reject(new Error("CDP socket closed before evaluation")));
    });
  } finally {
    socket.close();
  }
}
