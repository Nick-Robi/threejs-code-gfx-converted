import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import * as esbuild from "esbuild";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const outDir = path.resolve(__dirname, "../assets/sandbox");

const VENDOR_IMPORTS = new Set([
  "three",
  "three/raw",
  "three/webgpu",
  "three/webgpu/raw",
  "three/tsl",
  "react",
  "react-dom",
  "react-dom/client",
  "react/jsx-runtime",
  "react/jsx-dev-runtime",
  "@react-three/fiber",
  "@react-three/fiber/raw",
  "@react-three/drei",
  "three-stdlib",
  "three-custom-shader-material",
  "three-custom-shader-material/vanilla",
  "three-mesh-bvh",
  "simplex-noise",
  "maath",
  "three/examples/jsm/loaders/GLTFLoader.js",
  "three/addons/loaders/GLTFLoader.js",
  "three/examples/jsm/loaders/KTX2Loader.js",
  "three/addons/loaders/KTX2Loader.js",
  "three/examples/jsm/libs/meshopt_decoder.module.js",
  "three/addons/libs/meshopt_decoder.module.js",
  "three/examples/jsm/environments/RoomEnvironment.js",
  "three/addons/environments/RoomEnvironment.js",
  "three/examples/jsm/utils/BufferGeometryUtils.js",
  "three/addons/utils/BufferGeometryUtils.js",
]);

function createVendorGlobalPlugin() {
  return {
    name: "t2a-vendor-global",
    setup(build) {
      build.onResolve({ filter: /.*/ }, (args) => {
        if (VENDOR_IMPORTS.has(args.path)) {
          return { path: args.path, namespace: "t2a-vendor" };
        }
        return null;
      });
      build.onLoad({ filter: /.*/, namespace: "t2a-vendor" }, (args) => {
        const key = JSON.stringify(args.path);
        const contents = `const m = globalThis.__T2A_VENDOR__[${key}]; export default ("default" in m ? m.default : m); export const __ns = m;`;
        return { contents, loader: "js" };
      });
    },
  };
}

export async function buildRuntime() {
  const { outputFiles } = await esbuild.build({
    entryPoints: [path.join(__dirname, "src/bridge.mjs")],
    write: false,
    bundle: true,
    minify: true,
    format: "esm",
    platform: "browser",
    target: ["es2022"],
    legalComments: "none",
    plugins: [createVendorGlobalPlugin()],
  });
  return outputFiles[0].text;
}

async function main() {
  await esbuild.build({
    entryPoints: [path.join(__dirname, "src/vendor.mjs")],
    outfile: path.join(outDir, "vendor.min.js"),
    bundle: true,
    minify: true,
    format: "esm",
    platform: "browser",
    target: ["es2022"],
    legalComments: "none",
    define: { "process.env.NODE_ENV": '"production"' },
  });
  const vendorOut = path.join(outDir, "vendor.min.js");
  // WHY(compat): Upstream `vendor.min.js` BarrierNode comment emits a trailing space before newline that fails git diff check.
  const cleanedVendor = fs.readFileSync(vendorOut, "utf8").replace("addFlowCode(`\t// ${a}() \n`)", "addFlowCode(`\t// ${a}()\n`)");
  fs.writeFileSync(vendorOut, cleanedVendor, "utf8");

  fs.writeFileSync(path.join(outDir, "runtime.min.js"), await buildRuntime());

  const basisSrcDir = path.join(__dirname, "node_modules/three/examples/jsm/libs/basis");
  const basisDstDir = path.join(outDir, "basis");
  fs.mkdirSync(basisDstDir, { recursive: true });
  for (const fname of ["basis_transcoder.js", "basis_transcoder.wasm"]) {
    fs.copyFileSync(path.join(basisSrcDir, fname), path.join(basisDstDir, fname));
  }
}

if (import.meta.main) await main();
