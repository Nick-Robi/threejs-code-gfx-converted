import * as THREE from "three/webgpu";
import {
  abs,
  clamp,
  cos,
  float,
  mix,
  mx_fractal_noise_float,
  mx_noise_float,
  mx_worley_noise_float,
  normalLocal,
  normalWorld,
  positionLocal,
  positionWorld,
  pow,
  sin,
  smoothstep,
  vec3,
} from "three/tsl";

function hexVec3(hex) {
  const c = new THREE.Color(hex);
  return vec3(c.r, c.g, c.b);
}

export function createTslMaterial(preset, cfg = {}) {
  const c1 = hexVec3(cfg.c1 || "#525e6c");
  const c2 = hexVec3(cfg.c2 || "#9aa6b4");
  const scale = cfg.scale ?? 3.5;
  const mat = new THREE.MeshPhysicalNodeMaterial({
    name: cfg.name || `tsl_${preset}`,
    clearcoat: cfg.clearcoat ?? 0.25,
    clearcoatRoughness: cfg.clearcoatRoughness ?? 0.32,
    sheen: cfg.sheen ?? 0.0,
    iridescence: cfg.iridescence ?? 0.0,
    iridescenceIOR: 1.38,
    ior: cfg.ior ?? 1.5,
    transmission: cfg.transmission ?? 0.0,
    thickness: cfg.thickness ?? 0.18,
  });

  if (preset === "wood" || preset === "bark") {
    const fbm = mx_fractal_noise_float(positionWorld.mul(scale * 0.75), 4, 2.0, 0.5);
    const rings = sin(positionWorld.x.mul(10.5).add(positionWorld.z.mul(8.5)).add(fbm.mul(4.5))).mul(0.5).add(0.5);
    const furrow = smoothstep(0.12, 0.88, rings);
    mat.colorNode = mix(c1, c2, furrow);
    mat.roughnessNode = clamp(float(preset === "bark" ? 0.72 : 0.48).add(furrow.mul(0.24)), 0.32, 0.95);
    mat.metalnessNode = float(0.02);
  } else if (preset === "marble" || preset === "karstRock") {
    const warp = mx_fractal_noise_float(positionWorld.mul(scale * 0.75), 4, 2.1, 0.52);
    const vein = pow(float(1.0).sub(abs(sin(positionWorld.x.mul(4.2).add(positionWorld.y.mul(3.2)).add(warp.mul(3.4))))), float(1.6));
    mat.colorNode = mix(c1, c2, clamp(vein, 0.0, 1.0));
    mat.roughnessNode = clamp(float(preset === "marble" ? 0.18 : 0.78).add(vein.mul(0.22)), 0.12, 0.94);
    mat.metalnessNode = float(0.04);
  } else if (preset === "rust" || preset === "patinaBronze") {
    const n = mx_fractal_noise_float(positionWorld.mul(scale), 4, 2.0, 0.5).mul(0.5).add(0.5);
    const mask = smoothstep(0.38, 0.74, n.add(normalWorld.y.mul(0.22)));
    mat.colorNode = mix(c1, c2, mask);
    mat.roughnessNode = clamp(mix(float(0.24), float(0.84), mask), 0.18, 0.92);
    mat.metalnessNode = clamp(mix(float(0.88), float(0.14), mask), 0.08, 0.94);
  } else if (preset === "bricks" || preset === "romanPaving") {
    const bx = abs(sin(positionWorld.x.mul(7.5)));
    const by = abs(sin(positionWorld.y.mul(12.0)));
    const mortar = smoothstep(0.06, 0.44, bx.mul(by));
    const grain = mx_noise_float(positionWorld.mul(scale * 1.4)).mul(0.5).add(0.5);
    mat.colorNode = mix(c2, c1.mul(float(0.82).add(grain.mul(0.32))), mortar);
    mat.roughnessNode = clamp(float(0.76).add(grain.mul(0.18)), 0.55, 0.96);
    mat.metalnessNode = float(0.03);
  } else if (preset === "scales" || preset === "coral") {
    const cell = clamp(mx_worley_noise_float(positionWorld.mul(scale * 2.4)), 0.0, 1.0);
    mat.colorNode = mix(c1, c2, smoothstep(0.12, 0.78, cell));
    mat.roughnessNode = clamp(float(0.28).add(cell.mul(0.38)), 0.2, 0.85);
    mat.metalnessNode = float(cfg.metalness ?? 0.08);
  } else if (preset === "crystal" || preset === "ice") {
    const strata = sin(positionWorld.y.mul(10.0).add(positionWorld.x.mul(5.0))).mul(0.5).add(0.5);
    const facet = abs(cos(positionWorld.x.mul(8.0).sub(positionWorld.z.mul(7.0))));
    mat.colorNode = mix(c1, c2, smoothstep(0.2, 0.85, strata));
    mat.roughnessNode = clamp(float(0.08).add(facet.mul(0.18)), 0.06, 0.36);
    mat.metalnessNode = float(0.12);
    if (cfg.emissive) {
      mat.emissiveNode = hexVec3(cfg.emissive).mul(pow(strata.mul(facet), float(2.0)).mul(cfg.emissiveIntensity ?? 1.8));
    }
  } else if (preset === "sand" || preset === "concrete" || preset === "roughClay") {
    const n = mx_fractal_noise_float(positionWorld.mul(scale * 2.2), 3, 2.0, 0.5).mul(0.5).add(0.5);
    const ripple = sin(positionWorld.x.mul(16.0).add(n.mul(2.0))).mul(0.5).add(0.5);
    mat.colorNode = mix(c1, c2, n.mul(0.7).add(ripple.mul(0.3)));
    mat.roughnessNode = clamp(float(0.78).add(n.mul(0.16)), 0.65, 0.96);
    mat.metalnessNode = float(0.02);
  } else if (preset === "foliage") {
    const n = mx_noise_float(positionWorld.mul(scale * 1.2)).mul(0.5).add(0.5);
    const topSun = smoothstep(-0.35, 0.85, normalWorld.y);
    mat.colorNode = mix(c1, c2, n.mul(0.45).add(topSun.mul(0.55)));
    mat.roughnessNode = clamp(float(0.48).add(n.mul(0.24)), 0.35, 0.82);
    mat.metalnessNode = float(0.01);
  } else if (preset === "lava" || preset === "runic") {
    const cell = clamp(mx_worley_noise_float(positionWorld.mul(scale * 2.0)), 0.0, 1.0);
    const crack = pow(smoothstep(0.55, 0.96, float(1.0).sub(cell)), float(2.2));
    mat.colorNode = mix(c1, c2, crack);
    mat.roughnessNode = clamp(mix(float(0.84), float(0.2), crack), 0.16, 0.92);
    mat.metalnessNode = float(0.12);
    mat.emissiveNode = hexVec3(cfg.emissive || cfg.c2 || "#ff6a1a").mul(crack.mul(cfg.emissiveIntensity ?? 2.6));
  } else {
    const n = mx_fractal_noise_float(positionWorld.mul(scale), 3, 2.0, 0.5).mul(0.5).add(0.5);
    mat.colorNode = mix(c1, c2, n);
    mat.roughnessNode = clamp(float(cfg.roughness ?? 0.38).add(n.mul(0.2)), 0.1, 0.92);
    mat.metalnessNode = float(cfg.metalness ?? 0.55);
  }

  if (cfg.displaceAmp && cfg.displaceAmp > 0) {
    const d = sin(positionLocal.y.mul(10.0).add(positionLocal.x.mul(7.0)))
      .mul(cos(positionLocal.z.mul(8.0)))
      .mul(cfg.displaceAmp);
    mat.positionNode = positionLocal.add(normalLocal.mul(d));
  }
  return mat;
}

export function makeTslPalette(spec) {
  return {
    primary: createTslMaterial(spec.tslPrimary || "rust", {
      name: "tsl_primary",
      c1: spec.primary || "#4b5563",
      c2: spec.primaryAlt || "#9ca3af",
      scale: spec.scale ?? 3.4,
      clearcoat: spec.clearcoat ?? 0.3,
      displaceAmp: spec.displaceAmp ?? 0,
      metalness: spec.primaryMetal ?? 0.5,
      roughness: spec.primaryRough ?? 0.4,
    }),
    secondary: createTslMaterial(spec.tslSecondary || "concrete", {
      name: "tsl_secondary",
      c1: spec.secondary || "#262c34",
      c2: spec.secondaryAlt || "#4a5462",
      scale: (spec.scale ?? 3.4) * 1.2,
      metalness: spec.secondaryMetal ?? 0.25,
      roughness: spec.secondaryRough ?? 0.65,
    }),
    accent: createTslMaterial(spec.tslAccent || "patinaBronze", {
      name: "tsl_accent",
      c1: spec.accent || "#b8842d",
      c2: spec.accentAlt || "#34786b",
      scale: 4.0,
      clearcoat: 0.45,
      iridescence: spec.iridescence ?? 0.0,
    }),
    glow: createTslMaterial("crystal", {
      name: "tsl_glow",
      c1: spec.glow || "#38bdf8",
      c2: "#eef9ff",
      emissive: spec.glow || "#38bdf8",
      emissiveIntensity: 2.4,
      clearcoat: 0.9,
    }),
    glass: createTslMaterial("crystal", {
      name: "tsl_glass",
      c1: spec.glass || "#cdeeff",
      c2: "#ffffff",
      transmission: 0.85,
      ior: 1.52,
      thickness: 0.18,
      clearcoat: 0.9,
    }),
  };
}
