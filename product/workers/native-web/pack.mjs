import { createHash } from "node:crypto";
import { closeSync, openSync, readFileSync, realpathSync, renameSync, unlinkSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { gzipSync } from "node:zlib";

const args = process.argv.slice(2);
const viewer = args[0] === "--viewer";
if (viewer) args.shift();
if (args.length > 2) throw Error("Usage: node pack.mjs [--viewer] [material-directory] [output.html]");
const dir = realpathSync(args[0] || import.meta.dirname);
const output = resolve(args[1] || join(dir, viewer ? "Native-Viewer.html" : "Native-Preview.html"));
if (!output.toLowerCase().endsWith(".html") || output.toLowerCase() === join(import.meta.dirname, "player.html").toLowerCase()) {
  throw Error("Choose an HTML output other than the source player.html");
}

function resources(scene) {
  if (scene.version !== 1 || !scene.draws.length) throw Error("Invalid native material package");
  const paths = new Set(scene.textures.map(t => t.data));
  for (const draw of scene.draws) {
    for (const path of [draw.vs, draw.fs, draw.indices]) paths.add(path);
    for (const item of [...draw.attributes, ...draw.bindings]) {
      for (const path of item.data ?? []) paths.add(path);
    }
  }
  return paths;
}

const template = file => readFileSync(join(import.meta.dirname, file), "utf8");
const marker = '<script src="controls.js"></script>';
const html = template("player.html").replace('<script src="native.js"></script>', () => "<script>" + template("native.js") + "</script>");
const [prefix, suffix] = html.split(marker);
if (!suffix) throw Error("Missing script slot in player.html");
const tmp = output + "." + process.pid + ".tmp";
const fd = openSync(tmp, "wx");
function embed(path, bytes) {
  const encoded = gzipSync(bytes, { level: 3 }).toString("base64");
  writeFileSync(fd, '<script type="application/octet-stream" data-file="' + path + '">' + encoded + '</script>\n');
}
try {
  try {
    writeFileSync(fd, prefix);
    if (!viewer) {
      const manifest = readFileSync(join(dir, "material.json"));
      embed("material.json", manifest);
      for (const path of resources(JSON.parse(manifest))) {
        const match = /^data\/([a-f0-9]{64})\.(bin|wgsl)$/.exec(path);
        if (!match) throw Error("Invalid native material resource path");
        const file = realpathSync(join(dir, path));
        if (dirname(file) !== join(dir, "data")) throw Error("Resource outside material data");
        const data = readFileSync(file);
        if (createHash("sha256").update(data).digest("hex") !== match[1]) throw Error("Content hash mismatch for " + path);
        embed(path, data);
      }
    }
    writeFileSync(fd, "<script>" + template("controls.js") + "</script>" + suffix);
  } finally {
    closeSync(fd);
  }
  renameSync(tmp, output);
  console.log(output);
} catch (error) {
  unlinkSync(tmp);
  throw error;
}
