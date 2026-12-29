function buildHair(c) {
  const { T, h, hd, palette, detailed, w, eyeY, rand } = c;
  const group = part(c, "Hair"), style = w.hair_style;
  const bob = style === "layered_bob", long = style === "long_flowing", wolf = style === "wolf_cut";
  const twin = style === "twin_tails", pony = style === "high_ponytail", spikes = style === "short_spiky";
  const loaded = w.accessory === "katana" || w.accessory === "backpack";
  const cape = w.outerwear === "cape" || w.outerwear === "trench_coat";
  const collar = (cape || w.outerwear === "vest" ? 177 : w.top === "hoodie" ? 157 : 119) + 8 * (c.width - 1);
  c.backSpace = (long || twin || pony ? 48 : wolf ? 26 : 0) + (cape ? 18 : 0);
  if (w.accessory === "backpack" && (long || wolf || pony)) {
    c.backSpace = Math.max(c.backSpace, collar - 80, pony ? 94 : 0);
  }
  const material = finish(c, "#ffffff", "hair"), root = new T.Color(palette.hair_root), tip = new T.Color(palette.hair);
  const crown = [[130, 94, 100], [163, 97, 101], [187, 92, 96], [214, 78, 80],
    [235, 56, 57], [248, 34, 34], [253, 12, 12]].map(([y, rx, rz]) => [...hd(0, y, -10), rx * h * (c.real ? 1.06 : 1), rz * h * (c.real ? 1.08 : 1)]);
  const scalp = loftClosed(c, smoothRows(crown, detailed ? 2 : 1), detailed ? 32 : 20, {
    warp(p, a, t) {
      const hairline = c.real ? 27 * ease((Math.cos(a) - .44) * 3) : 0;
      p.y += h * (1 - t) ** 3 * (hairline - 40 * (1 - Math.cos(a)));
    }
  });
  function shade(g, along, tint) {
    const { position, uv } = g.attributes, colors = [];
    for (let i = 0; i < position.count; i++) {
      const height = (position.getY(i) / c.unit - c.chin) / h;
      const t = along(i), u = uv.getX(i);
      const strand = 1 + .072 * Math.cos(u * Math.PI * 4);
      const value = root.clone().lerp(tip, ease(t * 2.7)).multiplyScalar(tint * strand * (1 - .29 * t ** 4));
      if (c.real) value.lerp(new T.Color("#b97648"), .06 * ease(t * 2));
      colors.push(...value.toArray());
      uv.setY(i, .08 + .91 * ease((height + 100) / 401));
    }
    g.setAttribute("color", new T.Float32BufferAttribute(colors, 3));
  }
  shade(scalp, i => .72 * (1 - scalp.attributes.uv.getY(i)), 1.36);
  put(c, group, "Scalp", scalp, material, "Head");
  group.userData.t2aHair = { style, root: palette.hair_root, tip: palette.hair, stiffness: c.physics.hair_stiffness,
    drag: c.physics.hair_drag, chains: c.assembly.userData.t2aPhysics.springBones.springs.filter(s => s.type === "hair").map(s => s.name) };
  function lock(label, chain, count, path, across, width, thick, detail = false) {
    const rows = path.map(([x, y, z, size]) => {
      const point = hd(x, y, z);
      if (chain.startsWith("Hair_Side")) {
        const fall = ease((85 - y * h) / 87);
        point[2] += fall * Math.max(0, 90 + 10 * c.width + 12 * ease(-y / 55) - point[2]);
      }
      return [...point, h * Math.max(.77, size * width), h * Math.max(.62, size * thick)];
    });
    const segments = detailed ? 2 : 1, sides = detail ? 4 : detailed ? 8 : 6;
    const g = loftRibbon(c, rows, across, sides, segments);
    const end = (rows.length - 1) * segments, tint = (c.real ? 1.37 : 1.62) + rand() * (c.real ? .63 : .27);
    const bands = [[0, "Head"], ...Array.from({ length: count }, (_, j) => [(j + 1) / count, chain + "_" + j])];
    const along = i => {
      const index = g.userData.weld[i];
      if (index < (end + 1) * (sides + 1)) return Math.floor(index / (sides + 1)) / end;
      return index === g.attributes.position.count - 1 ? 1 : 0;
    };
    shade(g, along, tint);
    put(c, group, label, g, material, (_, i) => blendBands(along(i), bands));
  }
  const layers = detailed ? 2 : 1;
  for (let layer = 0; layer < layers; layer++) {
    const n = layer ? (wolf ? 13 : 8) : 13;
    for (let i = 0; i < n; i++) {
      const a = (i / (n - 1) - .5) * 3.62 + layer * .072, x = Math.sin(a), z = -Math.cos(a);
      const flare = 1 + rand() * .13, radial = (r, y, scale, drift = 0) =>
        [x * r + drift, y, z * r - 9 - (y < 0 ? Math.min(120, -y * .52) : 0), scale];
      const base = long ? -340 : wolf ? -118 : bob ? -20 : spikes ? 65 : 30;
      const bottom = base + rand() * (wolf ? 75 : 54) + layer * (long ? 106 : wolf ? 71 : 28);
      const peak = spikes ? 138 : (wolf ? 116 : 102) + layer * 7;
      const path = [radial(9, 246, .38), radial(57, wolf ? 240 : 232, .84), radial(wolf ? 96 : 86, 199, 1), radial(peak, 143, 1),
        radial(peak * flare, 97, .94), radial(99 * flare, (95 + bottom) / 2, .68, x * 8),
        radial((spikes ? 142 : wolf ? 106 + 15 * Math.sin(i * 4) : 82) * flare, bottom, .026, 12 * Math.sin(2 * a))];
      if (long || wolf) {
        const spread = (1 - Math.abs(x)) * (loaded ? 7 : 18) + layer * 6;
        const sweep = (collar + spread) / h;
        if (long) {
          path.splice(5, 0, [x * 121, 28, -sweep + 17, .91]);
          path[6][2] = -sweep - 15;
          path[7][2] = -sweep - (loaded ? 18 : 33 + 21 * flare);
        } else if (Math.abs(a) > 1.15) {
          path[5][1] = 77 + layer * 13;
          path[6][1] = 24 + 13 * Math.cos(3 * a) + layer * 35;
          path[6][2] += 18 * Math.sin(4 * a);
        } else {
          path[5][1] = Math.max(24, (76 + bottom) / 2);
          path[5][2] = -sweep + 10;
          path[6][2] = -sweep - 7 - 12 * Math.cos(3 * a);
        }
      }
      lock("Mantle_" + layer + "_" + i, "Hair_Back", 4, path, [-z, 0, x], layer ? 15 : wolf ? 26 : 22, layer ? 6 : wolf ? 13 : 10);
    }
  }
  const bangs = [[-84, 25, -8], [-69, 26, -13], [-53, 15, 4], [-35, 6, 5], [-16, -13, 3],
    [-4, -16, 17], [14, 19, 11], [42, 31, 13], [68, 14, 4]];
  bangs.forEach(([x, offset, sweep], i) => {
    const side = Math.sign(x), rootX = 18 + .18 * x, length = spikes ? 39 : 0;
    const edge = eyeY + Math.max(offset, Math.abs(x) < 20 ? 1 : 18) + length + (c.real ? 8 : 0), z = 99 - .0054 * x * x;
    lock("Fringe_" + i, "Hair_Bangs", 3, [[rootX, 244, 9, .46], [x * .41 + 12, 227, 55, .98],
      [x * .77 + 8, c.real ? 202 : 187, z - 6, 1], [x + sweep, edge + (c.real ? 29 : 37), z + 5, .66],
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
    if (wolf) for (let i = 0; i < (detailed ? 6 : 3); i++) {
      const x = 69 + 5 * i, y = -54 + 20 * i + rand() * 13;
      lock("Feather_" + tag + i, "Hair_Side_" + tag, 3, [[20 * d, 251, 1, .4], [64 * d, 218, 59, 1],
        [x * d, 159, 73 - i * 3, .95], [(x + 4) * d, 86, 71 - i * 3, .73],
        [(x - 8) * d, y + 36, 58 - i * 5, .44], [(x + 6) * d, y, 53 - i * 5, .025]],
        [.76, 0, -.65 * d], i % 2 ? 5 : 10, 3);
    }
    if (wolf) for (let i = 0; i < (detailed ? 3 : 2); i++) {
      const offset = 19 * i;
      lock("Layer_" + tag + i, "Hair_Side_" + tag, 3, [[-13 * d, 244, 19, .23], [51 * d, 228, 58 - offset, 1],
        [91 * d, 184, 52 - offset, 1], [(111 + i * 3) * d, 134, 33 - offset, .81],
        [(114 + i * 3) * d, 87 - 14 * i, 17 - offset, .45], [(133 - i * 2) * d, 74 - 15 * i, 12 - offset, .025]],
      [.48, 0, -.88 * d], 11 + 2 * i, 5);
    }
    if (detailed) lock("Flyaway_" + tag, "Hair_Side_" + tag, 3, [[45 * d, 230, 34, .8],
      [101 * d, 177, 46, 1], [117 * d, 112, 49, .83], [137 * d, 86, 58, .18]], [1, 0, 0], 2, 1.3, true);
    if (!twin && !(pony && d > 0)) continue;
    const x = twin ? 98 * d : 0;
    put(c, group, "HairTie_" + tag, oval(c, hd(x, 186, -76), [27 * h, 21 * h, 24 * h]), finish(c, palette.accent, "fabric"), "Head");
    const locks = detailed ? 8 : 6;
    for (let i = 0; i < locks; i++) {
      const a = Math.PI * 2 * i / locks, u = Math.sin(a), v = Math.cos(a);
      const spread = twin ? 1 : .24;
      const sweep = (z, dz) => loaded ? -(z + dz * v) / h : -(z + 22 + dz * v) / h;
      lock("Cascade_" + tag + i, "Hair_Tail_" + tag, 5, [[x, 186, -76, .54],
        [x + 43 * d * spread + 17 * u, 210 + 13 * v, -128, 1], [x + 76 * d * spread + 28 * u, 136, -166 + 26 * v, 1],
        [x + 87 * d * spread + 24 * u, -24, sweep(pony ? 184 : 164, 13), .93],
        [x + 109 * d * spread + 23 * u, -173, sweep(179, 12), .7],
        [x + 92 * d * spread + 29 * u, -290 - rand() * 126, sweep(pony ? 190 : 199, 12), .03]],
      [1, 0, 0], 18, 12);
    }
  }
}
