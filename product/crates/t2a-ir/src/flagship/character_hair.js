function buildHair(c) {
  const { T, h, hd, palette, detailed, w, eyeY, rand } = c;
  const group = part(c, "Hair"), style = w.hair_style;
  const bob = style === "layered_bob", long = style === "long_flowing", wolf = style === "wolf_cut";
  const twin = style === "twin_tails", pony = style === "high_ponytail", spikes = style === "short_spiky";
  const material = finish(c, "#ffffff", "hair"), root = new T.Color(palette.hair_root), tip = new T.Color(palette.hair);
  const crown = [[130, 91, 96], [163, 94, 98], [187, 89, 93], [214, 76, 78],
    [235, 56, 57], [248, 34, 34], [253, 12, 12]].map(([y, rx, rz]) => [...hd(0, y, -10), rx * h, rz * h]);
  const scalp = loftClosed(c, smoothRows(crown, detailed ? 3 : 2), detailed ? 40 : 24, {
    warp(p, a, t) {
      p.y -= h * (1 - t) ** 3 * 80 * (1 - Math.cos(a)) * .5;
    }
  });
  put(c, group, "Scalp", scalp, finish(c, palette.hair_root), "Head", .62);
  group.userData.t2aHair = { style, root: palette.hair_root, tip: palette.hair, stiffness: c.physics.hair_stiffness,
    drag: c.physics.hair_drag, chains: c.assembly.userData.t2aPhysics.springBones.springs.filter(s => s.type === "hair").map(s => s.name) };
  function lock(label, chain, count, path, across, width, thick, detail = false) {
    const rows = path.map(([x, y, z, size]) => [...hd(x, y, z), h * Math.max(.77, size * width), h * Math.max(.62, size * thick)]);
    const segments = detailed ? 5 : 3, sides = detail ? 6 : detailed ? 12 : 8;
    const g = loftRibbon(c, rows, across, sides, segments);
    const end = (rows.length - 1) * segments, colors = [], tint = .9 + rand() * .23;
    const bands = [[0, "Head"], ...Array.from({ length: count }, (_, j) => [(j + 1) / count, chain + "_" + j])];
    const along = i => {
      const index = g.userData.weld[i];
      if (index < (end + 1) * (sides + 1)) return Math.floor(index / (sides + 1)) / end;
      return index === g.attributes.position.count - 1 ? 1 : 0;
    };
    for (let i = 0; i < g.attributes.position.count; i++) {
      const t = along(i);
      const sheen = Math.exp(-(((t - .46) / .07) ** 2)) * (c.real ? .09 : .24);
      colors.push(...root.clone().lerp(tip, ease(t * 2.2)).multiplyScalar(tint * (1 - .32 * t ** 4) + sheen).toArray());
    }
    g.setAttribute("color", new T.Float32BufferAttribute(colors, 3));
    put(c, group, label, g, material, (_, i) => blendBands(along(i), bands), detail ? 0 : .47);
  }
  const layers = detailed ? 2 : 1;
  for (let layer = 0; layer < layers; layer++) {
    const n = layer ? 17 : 13;
    for (let i = 0; i < n; i++) {
      const a = (i / (n - 1) - .5) * 3.62 + layer * .072, x = Math.sin(a), z = -Math.cos(a);
      const flare = 1 + rand() * .13, radial = (r, y, scale, drift = 0) =>
        [x * r + drift, y, z * r - 9 - (y < 0 ? Math.min(120, -y * .52) : 0), scale];
      const base = long ? -340 : wolf ? -106 : bob ? -20 : spikes ? 65 : 30;
      const bottom = base + rand() * 54 + layer * (long ? 106 : 28);
      const peak = spikes ? 138 : 102 + layer * 7;
      const path = [radial(9, 246, .38), radial(57, 232, .84), radial(86, 199, 1), radial(peak, 143, 1),
        radial(peak * flare, 97, .94), radial(99 * flare, (95 + bottom) / 2, .68, x * 8),
        radial((spikes ? 142 : 82) * flare, bottom, .026, 12 * Math.sin(2 * a))];
      if (long) {
        path[5][2] = Math.min(path[5][2], -168);
        path[6][2] = Math.min(path[6][2], -211);
      }
      lock("Mantle_" + layer + "_" + i, "Hair_Back", 4, path, [-z, 0, x], layer ? 13 : 22, layer ? 5 : 10);
    }
  }
  const bangs = [[-84, 25, -8], [-69, 26, -13], [-53, 15, 4], [-35, 6, 5], [-16, -13, 3],
    [-4, -16, 17], [14, 19, 11], [42, 31, 13], [68, 14, 4]];
  bangs.forEach(([x, offset, sweep], i) => {
    const side = Math.sign(x), rootX = 18 + .18 * x, length = spikes ? 39 : 0;
    const edge = eyeY + offset + length, z = 99 - .0054 * x * x;
    lock("Fringe_" + i, "Hair_Bangs", 3, [[rootX, 244, 9, .46], [x * .41 + 12, 227, 55, .98],
      [x * .77 + 8, 187, z - 6, 1], [x + sweep, edge + 37, z + 5, .66],
      [x + side * (spikes ? 32 : -8), edge, z + (spikes ? 27 : 0), .024]], [1, 0, -.32 * side], 17, 6.5);
  });
  for (const { d, tag } of c.sides) {
    for (let i = 0; i < (detailed ? 5 : 3); i++) {
      const tipY = spikes ? 73 : (bob && d < 0 && i === 1 ? -51 : 11 + 17 * i) - (wolf ? 54 : 0);
      const path = [[36 * d, 233, 27, .48], [78 * d, 196, 43 - i * 6, 1],
        [(91 + i * 2) * d, 122, 49 - i * 8, 1], [(90 + i * 3) * d, (122 + tipY) / 2, 54 - i * 8, .68],
        [(spikes ? 127 : 70 + i * 6) * d, tipY, 46 - i * 4, .03]];
      lock("Temple_" + tag + i, "Hair_Side_" + tag, 3, path, [.51, 0, -.86 * d], i ? 12 : 17, 6);
    }
    if (detailed) lock("Flyaway_" + tag, "Hair_Side_" + tag, 3, [[45 * d, 230, 34, .8],
      [101 * d, 177, 46, 1], [117 * d, 112, 49, .83], [137 * d, 86, 58, .18]], [1, 0, 0], 2, 1.3, true);
    if (!twin && !(pony && d > 0)) continue;
    const x = twin ? 98 * d : 0;
    put(c, group, "HairTie_" + tag, oval(c, hd(x, 186, -76), [27 * h, 21 * h, 24 * h]), finish(c, palette.accent, "fabric"), "Head", .7);
    const locks = detailed ? 11 : 7;
    for (let i = 0; i < locks; i++) {
      const a = Math.PI * 2 * i / locks, u = Math.sin(a), v = Math.cos(a);
      const spread = twin ? 1 : .24;
      lock("Cascade_" + tag + i, "Hair_Tail_" + tag, 5, [[x, 186, -76, .54],
        [x + 43 * d * spread + 17 * u, 210 + 13 * v, -128, 1], [x + 76 * d * spread + 28 * u, 136, -166 + 26 * v, 1],
        [x + 61 * d * spread + 24 * u, -24, -188 + 25 * v, .93],
        [x + 109 * d * spread + 23 * u, -173, -221 + 24 * v, .7],
        [x + 71 * d * spread + 29 * u, -290 - rand() * 126, -273 + 27 * v, .03]],
      [1, 0, 0], 18, 12);
    }
  }
}
