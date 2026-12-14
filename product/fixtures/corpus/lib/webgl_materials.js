import * as THREE from "three";
import CustomShaderMaterial from "three-custom-shader-material/vanilla";

export function makeCanvasPatternTex(kind, c1, c2, repeat = [2, 2]) {
  const raw = document.createElement("canvas");
  raw.width = 256;
  raw.height = 256;
  const rctx = raw.getContext("2d");
  if (rctx) {
    rctx.fillStyle = c1;
    rctx.fillRect(0, 0, 256, 256);
    rctx.fillStyle = c2;
    rctx.strokeStyle = c2;
    if (kind === "stripes") {
      for (let y = 0; y < 256; y += 32) rctx.fillRect(0, y, 256, 14);
    } else if (kind === "bricks") {
      for (let r = 0; r < 6; r += 1) {
        const off = (r % 2) * 32;
        for (let c = -1; c < 5; c += 1) rctx.fillRect(c * 64 + off + 5, r * 42 + 5, 54, 32);
      }
    } else if (kind === "panels") {
      rctx.lineWidth = 6;
      rctx.strokeRect(10, 10, 236, 236);
      rctx.strokeRect(10, 128, 236, 4);
      for (const [x, y] of [[26, 26], [230, 26], [26, 230], [230, 230]]) {
        rctx.beginPath();
        rctx.arc(x, y, 8, 0, Math.PI * 2);
        rctx.fill();
      }
    } else if (kind === "scales") {
      for (let r = 0; r < 5; r += 1) {
        for (let c = 0; c < 5; c += 1) {
          rctx.beginPath();
          rctx.arc(c * 52 + (r % 2) * 26, r * 52 + 26, 22, 0, Math.PI);
          rctx.fill();
        }
      }
    } else {
      for (let i = 0; i < 48; i += 1) {
        const x = ((i * 73) % 232) + 8;
        const y = ((i * 41) % 232) + 8;
        rctx.fillRect(x, y, 20, 8);
      }
    }
  }
  const canvas = document.createElement("canvas");
  canvas.width = 256;
  canvas.height = 256;
  const ctx = canvas.getContext("2d");
  if (ctx) {
    ctx.fillStyle = c1;
    ctx.fillRect(0, 0, 256, 256);
    ctx.filter = "blur(2.6px)";
    ctx.drawImage(raw, 0, 0);
  }
  const tex = new THREE.CanvasTexture(canvas);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.wrapS = THREE.RepeatWrapping;
  tex.wrapT = THREE.RepeatWrapping;
  tex.repeat.set(Math.min(1.0, repeat[0]), Math.min(1.0, repeat[1]));
  tex.needsUpdate = true;
  return tex;
}

export function makeDataBumpTex(seed = 1, size = 128) {
  const data = new Uint8Array(size * size * 4);
  for (let y = 0; y < size; y += 1) {
    for (let x = 0; x < size; x += 1) {
      const v = Math.sin(x * 0.25 + seed) * Math.cos(y * 0.25 - seed * 0.7) * 0.5 + 0.5;
      const g = Math.max(0, Math.min(255, Math.round(v * 255)));
      const idx = (y * size + x) * 4;
      data[idx] = g;
      data[idx + 1] = g;
      data[idx + 2] = g;
      data[idx + 3] = 255;
    }
  }
  const tex = new THREE.DataTexture(data, size, size, THREE.RGBAFormat);
  tex.wrapS = THREE.RepeatWrapping;
  tex.wrapT = THREE.RepeatWrapping;
  tex.repeat.set(3, 3);
  tex.needsUpdate = true;
  return tex;
}

export function makeLeafCutoutMaps(baseHex = "#2e6e31", tipHex = "#8cd651") {
  const cCan = document.createElement("canvas");
  cCan.width = 128;
  cCan.height = 128;
  const cCtx = cCan.getContext("2d");
  const aCan = document.createElement("canvas");
  aCan.width = 128;
  aCan.height = 128;
  const aCtx = aCan.getContext("2d");
  if (cCtx && aCtx) {
    const g = cCtx.createLinearGradient(0, 128, 0, 0);
    g.addColorStop(0, baseHex);
    g.addColorStop(1, tipHex);
    cCtx.fillStyle = g;
    cCtx.fillRect(0, 0, 128, 128);
    aCtx.fillStyle = "#000000";
    aCtx.fillRect(0, 0, 128, 128);
    aCtx.fillStyle = "#ffffff";
    aCtx.beginPath();
    aCtx.moveTo(64, 124);
    aCtx.bezierCurveTo(14, 96, 16, 44, 64, 6);
    aCtx.bezierCurveTo(112, 44, 114, 96, 64, 124);
    aCtx.closePath();
    aCtx.fill();
  }
  const map = new THREE.CanvasTexture(cCan);
  map.colorSpace = THREE.SRGBColorSpace;
  map.needsUpdate = true;
  const alphaMap = new THREE.CanvasTexture(aCan);
  alphaMap.needsUpdate = true;
  return { map, alphaMap };
}

export function makeWebGlPalette(spec) {
  const mode = spec.matMode || "standard";
  const makeOne = (name, hex, rough, metal, opts = {}) => {
    if (mode === "physical") {
      return new THREE.MeshPhysicalMaterial({
        name,
        color: hex,
        roughness: rough,
        metalness: metal,
        clearcoat: opts.clearcoat ?? (metal > 0.4 ? 0.55 : 0.25),
        clearcoatRoughness: opts.clearcoatRoughness ?? 0.2,
        sheen: opts.sheen ?? (metal < 0.1 ? 0.35 : 0.0),
        sheenColor: new THREE.Color(opts.sheenColor ?? hex),
        sheenRoughness: 0.72,
        iridescence: opts.iridescence ?? 0.0,
        iridescenceIOR: 1.38,
        transmission: opts.transmission ?? 0.0,
        ior: opts.ior ?? 1.5,
        thickness: opts.thickness ?? 0.2,
        emissive: new THREE.Color(opts.emissive ?? "#000000"),
        emissiveIntensity: opts.emissiveIntensity ?? 0.0,
        vertexColors: !!opts.vertexColors,
        side: opts.doubleSided ? THREE.DoubleSide : THREE.FrontSide,
      });
    }
    if (mode === "textured") {
      const map = makeCanvasPatternTex(opts.pattern || "panels", hex, opts.altHex || "#d6dce4", opts.repeat || [2, 2]);
      const bumpMap = makeDataBumpTex(opts.seed || 3);
      return new THREE.MeshStandardMaterial({
        name,
        map,
        bumpMap,
        bumpScale: 0.012,
        roughness: rough,
        metalness: metal,
        emissive: new THREE.Color(opts.emissive ?? "#000000"),
        emissiveIntensity: opts.emissiveIntensity ?? 0.0,
      });
    }
    if (mode === "phong") {
      return new THREE.MeshPhongMaterial({
        name,
        color: hex,
        shininess: Math.max(8, Math.round((1 - rough) * 110)),
        specular: new THREE.Color(metal > 0.5 ? hex : "#555555"),
        emissive: new THREE.Color(opts.emissive ?? "#000000"),
        emissiveIntensity: opts.emissiveIntensity ?? 0.0,
      });
    }
    if (mode === "lambert") {
      return new THREE.MeshLambertMaterial({
        name,
        color: hex,
        emissive: new THREE.Color(opts.emissive ?? "#000000"),
        emissiveIntensity: opts.emissiveIntensity ?? 0.0,
      });
    }
    if (mode === "toon") {
      return new THREE.MeshToonMaterial({ name, color: hex });
    }
    if (mode === "basic") {
      return new THREE.MeshBasicMaterial({ name, color: hex });
    }
    if (mode === "shader") {
      const cA = new THREE.Color(hex);
      const cB = new THREE.Color(opts.altHex || hex).offsetHSL(0.05, 0.08, 0.14);
      return new THREE.ShaderMaterial({
        name,
        uniforms: { uColA: { value: cA }, uColB: { value: cB } },
        vertexShader: `varying vec3 vPos;\nvoid main() {\n  vec4 mp = vec4(position, 1.0);\n  #ifdef USE_INSTANCING\n  mp = instanceMatrix * mp;\n  #endif\n  vPos = (modelMatrix * mp).xyz;\n  gl_Position = projectionMatrix * viewMatrix * modelMatrix * mp;\n}`,
        fragmentShader: `uniform vec3 uColA;\nuniform vec3 uColB;\nvarying vec3 vPos;\nvoid main() {\n  float b = 0.5 + 0.5 * sin(vPos.y * 9.0 + vPos.x * 5.0);\n  gl_FragColor = vec4(mix(uColA, uColB, b), 1.0);\n  #include <tonemapping_fragment>\n  #include <colorspace_fragment>\n}`,
      });
    }
    if (mode === "obc") {
      const m = new THREE.MeshStandardMaterial({ name, color: hex, roughness: rough, metalness: metal });
      m.onBeforeCompile = (shader) => {
        shader.vertexShader = shader.vertexShader
          .replace("#include <common>", "#include <common>\nvarying vec3 vObcPos;")
          .replace("#include <begin_vertex>", "#include <begin_vertex>\nvObcPos = (modelMatrix * vec4(transformed, 1.0)).xyz;");
        shader.fragmentShader = shader.fragmentShader
          .replace("#include <common>", "#include <common>\nvarying vec3 vObcPos;")
          .replace("#include <color_fragment>", "#include <color_fragment>\nfloat obcBand = 0.85 + 0.15 * sin(vObcPos.y * 12.0 + vObcPos.z * 7.0);\ndiffuseColor.rgb *= obcBand;");
      };
      m.customProgramCacheKey = () => `corpus-obc-${name}`;
      return m;
    }
    if (mode === "csm") {
      return new CustomShaderMaterial({
        baseMaterial: THREE.MeshStandardMaterial,
        name,
        color: hex,
        roughness: rough,
        metalness: metal,
        vertexShader: `varying vec3 vCsmP; void main() { vCsmP = position; }`,
        fragmentShader: `varying vec3 vCsmP; void main() { float s = 0.82 + 0.18 * cos(vCsmP.y * 10.0 + vCsmP.x * 6.0); csm_DiffuseColor.rgb *= s; }`,
      });
    }
    return new THREE.MeshStandardMaterial({
      name,
      color: hex,
      roughness: rough,
      metalness: metal,
      emissive: new THREE.Color(opts.emissive ?? "#000000"),
      emissiveIntensity: opts.emissiveIntensity ?? 0.0,
      vertexColors: !!opts.vertexColors,
      side: opts.doubleSided ? THREE.DoubleSide : THREE.FrontSide,
    });
  };
  return {
    primary: makeOne("primary", spec.primary || "#6e7a88", spec.primaryRough ?? 0.42, spec.primaryMetal ?? 0.35, spec.primaryOpts || {}),
    secondary: makeOne("secondary", spec.secondary || "#3d4652", spec.secondaryRough ?? 0.56, spec.secondaryMetal ?? 0.5, spec.secondaryOpts || {}),
    accent: makeOne("accent", spec.accent || "#c98b32", spec.accentRough ?? 0.32, spec.accentMetal ?? 0.72, spec.accentOpts || {}),
    glow: makeOne("glow", spec.glow || "#55d4ff", 0.18, 0.05, { emissive: spec.glow || "#55d4ff", emissiveIntensity: 2.2 }),
    glass: new THREE.MeshPhysicalMaterial({
      name: "glass",
      color: spec.glass || "#d8f0ff",
      roughness: 0.08,
      metalness: 0.0,
      transmission: 0.85,
      ior: 1.5,
      thickness: 0.18,
      transparent: true,
    }),
  };
}
