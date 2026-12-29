export const VIEW_RIM_PROBES = [
  { nv: 0.9, azimuth: 0 }, { nv: 0.75, azimuth: 0 }, { nv: 0.6, azimuth: 0 }, { nv: 0.45, azimuth: 0 },
  { nv: 0.3, azimuth: 0 }, { nv: 0.15, azimuth: 0 }, { nv: 0.05, azimuth: 0 },
  { nv: 0.6, azimuth: 2.1 }, { nv: 0.3, azimuth: 4.2 }, { nv: -0.5, azimuth: 0 },
];
export const VIEW_RIM_NONE_EPS = 1.5e-3;
// WHY(invariant): `viewProbeVector` keeps the base bake just off the normal; float rounding at N.V = 1 makes `pow(1.0 - nv, p)` NaN.
export const VIEW_RIM_BASE_NV = 0.99999;
const ABS_TOL = 4e-3, REL_TOL = 0.03;

const dot3 = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const round6 = (v) => Number(v.toPrecision(6));

export function rimFalloff(nv, power, backface) {
  const facing = backface === "abs" ? Math.abs(nv) : Math.max(nv, 0);
  return Math.pow(Math.max(0, 1 - facing), power);
}

export function viewProbeVector(nv = VIEW_RIM_BASE_NV, azimuth = 0) {
  return [nv, Math.sqrt(Math.max(0, 1 - nv * nv)), azimuth];
}

const probeFalloff = (nv, power, backface) => rimFalloff(nv, power, backface) - rimFalloff(VIEW_RIM_BASE_NV, power, backface);

export function accumulateProbeResidual(base, probe, coverage) {
  const sum = [0, 0, 0];
  let sq = 0, count = 0;
  for (let i = 0; i < base.length; i += 4) {
    if (!(coverage[i] > 0.5)) continue;
    const r = probe[i] - base[i], g = probe[i + 1] - base[i + 1], b = probe[i + 2] - base[i + 2];
    if (!Number.isFinite(r + g + b)) continue;
    sum[0] += r; sum[1] += g; sum[2] += b; sq += r * r + g * g + b * b; count += 1;
  }
  const n = Math.max(1, count);
  return { mean: [sum[0] / n, sum[1] / n, sum[2] / n], meanSq: sq / n, count };
}

function residualAgainst(probes, amp, power, backface) {
  let sse = 0, worst = 0;
  for (const p of probes) {
    const f = probeFalloff(p.nv, power, backface);
    const e = Math.max(0, p.meanSq - 2 * f * dot3(amp, p.mean) + f * f * dot3(amp, amp));
    sse += e; worst = Math.max(worst, e);
  }
  return { rmse: Math.sqrt(sse / (3 * Math.max(1, probes.length))), worst: Math.sqrt(worst / 3) };
}

function solveAmplitude(probes, power) {
  const fm = [0, 0, 0];
  let ff = 0;
  for (const p of probes) {
    const f = probeFalloff(p.nv, power, "clamp");
    ff += f * f;
    for (let c = 0; c < 3; c += 1) fm[c] += f * p.mean[c];
  }
  const amp = ff > 1e-12 ? fm.map((v) => v / ff) : [0, 0, 0];
  return { amp, power, ...residualAgainst(probes, amp, power, "clamp") };
}

function searchPower(probes) {
  let best = null, bestIdx = 0;
  const grid = [];
  for (let p = 0.2; p <= 32; p *= 1.12) grid.push(p);
  grid.forEach((p, i) => {
    const s = solveAmplitude(probes, p);
    if (!best || s.rmse < best.rmse) { best = s; bestIdx = i; }
  });
  let lo = grid[Math.max(0, bestIdx - 1)], hi = grid[Math.min(grid.length - 1, bestIdx + 1)];
  for (let i = 0; i < 40; i += 1) {
    const a = lo + (hi - lo) * 0.382, b = lo + (hi - lo) * 0.618;
    if (solveAmplitude(probes, a).rmse < solveAmplitude(probes, b).rmse) hi = b; else lo = a;
  }
  const refined = solveAmplitude(probes, (lo + hi) * 0.5);
  return refined.rmse < best.rmse ? refined : best;
}

export function fitViewRim(probes, opts = {}) {
  const usable = probes.filter((p) => p.count > 0);
  if (usable.length === 0) return { kind: "none" };
  const peak = Math.sqrt(Math.max(...usable.map((p) => p.meanSq)) / 3);
  if (peak < VIEW_RIM_NONE_EPS) return { kind: "none" };
  const front = usable.filter((p) => p.nv >= 0), back = usable.filter((p) => p.nv < 0);
  const fit = searchPower(front);
  const strength = Math.max(Math.abs(fit.amp[0]), Math.abs(fit.amp[1]), Math.abs(fit.amp[2]));
  const tol = Math.max(ABS_TOL, REL_TOL * strength);
  const unfit = (reason) => ({ kind: "unfit", reason, rmse: round6(fit.rmse), peak: round6(peak) });
  if (!(strength >= VIEW_RIM_NONE_EPS) || fit.rmse > tol || fit.worst > 2 * tol) {
    return unfit(`residual does not follow rimColor * pow(1 - N.V, power) (fit RMSE ${fit.rmse.toFixed(4)} against tolerance ${tol.toFixed(4)})`);
  }
  let backface = "clamp";
  if (back.length > 0) {
    const clampErr = residualAgainst(back, fit.amp, fit.power, "clamp").rmse;
    const absErr = residualAgainst(back, fit.amp, fit.power, "abs").rmse;
    if (absErr < clampErr) backface = "abs";
    if (opts.doubleSided && Math.min(clampErr, absErr) > 2 * tol) {
      return unfit(`back faces of a double-sided material do not follow the rim model (RMSE ${Math.min(clampErr, absErr).toFixed(4)})`);
    }
  }
  return {
    kind: "rim", color: fit.amp.map((v) => round6(v / strength)), strength: round6(strength), power: round6(fit.power),
    backface, fitRmse: round6(fit.rmse),
  };
}

export function applyViewRimDiagnostics(diagnostics, result, symbol) {
  if (!result || result.kind === "none") return diagnostics;
  const kept = diagnostics.filter((d) => d.code !== "T2A_UNBAKEABLE_VIEW_DEPENDENT");
  if (result.kind === "rim") {
    kept.push({
      code: "T2A_VIEW_DEPENDENT_RIM_FITTED", severity: "info", kind: "view-dependent", symbol,
      message: `View-dependent Fresnel rim measured and exported as rim parameters (power ${result.power}, strength ${result.strength}, fit RMSE ${result.fitRmse}).`,
      remediation: "Consumers that ignore extras.three2assetViewRim show the view-independent baked base colour.",
    });
  } else {
    kept.push({
      code: "T2A_UNBAKEABLE_VIEW_DEPENDENT_UNFIT", severity: "warning", kind: "view-dependent", symbol,
      message: `Unbakeable view-dependent shading: ${result.reason}; the baked texture holds one frozen view.`,
      remediation: "Express the effect as an additive Fresnel rim, or as physical clearcoat/sheen/IOR parameters on a PBR material.",
    });
  }
  return kept;
}
