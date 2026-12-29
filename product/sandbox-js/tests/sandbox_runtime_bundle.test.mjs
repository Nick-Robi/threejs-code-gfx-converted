import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import { buildRuntime } from "../build.mjs";

test("the shipped sandbox runtime matches the production build", async () => {
  const shipped = await readFile(new URL("../../assets/sandbox/runtime.min.js", import.meta.url), "utf8");
  const built = await buildRuntime();
  assert.ok(
    shipped.replaceAll("\r\n", "\n") === built.replaceAll("\r\n", "\n"),
    "Stale runtime.min.js. Run npm run build --prefix product/sandbox-js and review the generated assets.",
  );
});
