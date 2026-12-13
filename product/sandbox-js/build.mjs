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

  await esbuild.build({
    entryPoints: [path.join(__dirname, "src/bridge.mjs")],
    outfile: path.join(outDir, "runtime.min.js"),
    bundle: true,
    minify: true,
    format: "esm",
    platform: "browser",
    target: ["es2022"],
    legalComments: "none",
    plugins: [createVendorGlobalPlugin()],
  });
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
