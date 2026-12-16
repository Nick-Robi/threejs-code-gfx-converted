function buildFlagshipCategory(c) {
  const { assembly, spec, palette, detailed, rand } = c;
  const layers = ["Base", "Mid", "Top"].map((name, order) => {
    const group = new c.T.Group();
    group.name = "T2A_Layer_" + name;
    group.userData = { order, period: [2, 2], plane: "XZ" };
    assembly.add(group);
    return group;
  });
  const [base, mid, top] = layers;
  assembly.userData.t2aTile = { period: [2, 2], origin: [-1, -1], axes: ["x", "z"], layers: layers.map(g => g.name) };
  const brick = spec.preset === "cutaway_brick", hull = spec.preset === "scifi_hull";
  const forest = spec.preset === "forest_floor", plaid = spec.preset === "anime_plaid";
  const substrate = plaid ? finish(c, palette.primary, "plaid") : hull ? finish(c, "#1a222e", "metal") :
    finish(c, brick ? "#c4a484" : forest ? "#4d3025" : "#575244", "stone");
  const square = loftClosed(c, [[0, -.12, 0, 1, 1], [0, 0, 0, 1, 1]], 4, {
    warp(p, a) {
      p.x = Math.sign(Math.sin(a + Math.PI / 4));
      p.z = Math.sign(Math.cos(a + Math.PI / 4));
    }
  });
  put(c, base, "Substrate", square, substrate);
  if (plaid) {
    const n = detailed ? 40 : 24, pitch = 2 / n;
    const paletteSet = [palette.primary, palette.secondary, palette.accent, "#282034"].map(v => finish(c, v, "fabric"));
    for (let i = 0; i < n; i++) {
      const u = -1 + (i + .5) * pitch;
      for (const vertical of [false, true]) {
        const rows = Array.from({ length: n * 2 + 1 }, (_, j) => {
          const t = j / n - 1;
          const y = .016 + .007 * Math.sin(Math.PI * (.5 * j + i)) * (vertical ? 1 : -1);
          return vertical ? [u, y, t, pitch * .478, .006] : [t, y, u, pitch * .478, .006];
        });
        const stripe = i % (n / 2), swatch = stripe === 1 ? 2 : stripe < n / 8 ? 3 : stripe < n / 4 ? 1 : 0;
        const g = loftClosed(c, rows, detailed ? 10 : 8, { warp(p, a, t, row) {
          const cross = Math.sin(a) * row[3];
          p.x = row[0] + (vertical ? cross : 0);
          p.y = row[1] + Math.cos(a) * row[4] * (vertical ? -1 : 1);
          p.z = row[2] + (vertical ? 0 : cross);
        } });
        put(c, vertical ? mid : top, (vertical ? "Warp" : "Weft") + i, g, paletteSet[swatch]);
      }
    }
    return;
  }
  if (hull) {
    const bolt = finish(c, "#aeafbb", "metal"), edge = finish(c, palette.accent, "glow");
    const enamel = finish(c, palette.primary, "paint"), steel = finish(c, palette.secondary, "metal");
    for (let i = 0; i < 4; i++) {
      for (let j = 0; j < 4; j++) {
        const x = -.75 + i * .5, z = -.75 + j * .5, key = i + "_" + j, vent = (i + j) % 3 === 0;
        put(c, mid, "Shield" + key, bevel(c, [x, .023, z], [.487, .063, .487], .19, 16), vent ? steel : enamel);
        if (vent) for (let k = -3; k <= 3; k++) {
          put(c, top, "Louver" + key + k, bevel(c, [x, .059, z + k * .049], [.313, .021, .026]), k ? bolt : edge);
        }
        else put(c, top, "Inset" + key, bevel(c, [x, .056, z], [.388, .013, .354], .28, 16), steel);
        if (detailed) for (const d of [-1, 1]) for (const f of [-1, 1]) {
          put(c, top, "Rivet" + key + d + f, oval(c, [x + d * .19, .054, z + f * .19], [.014, .008, .014], 8), bolt);
        }
      }
    }
    return;
  }
  if (brick) {
    const fired = ["#b35839", "#8e382e", "#ce7853", "#a64b32"].map(v => finish(c, v, "stone"));
    for (let j = 0; j < 8; j++) {
      const z = -.875 + j * .25;
      for (let i = 0; i < 4 + j % 2; i++) {
        const x = -1 + i * .5 + (j % 2 ? 0 : .25), mat = fired[(i % 4 + j * 3) % 4];
        const half = Math.abs(x) === 1, dy = .059 + .006 * Math.sin(j * 4 + i % 4);
        const rows = [[-.008, .23, .105], [.018, .239, .115], [dy, .238, .115], [dy + .01, .228, .103]];
        const g = loftClosed(c, rows.map(([h, w, r]) => [x, h, z, w, r]), 16, { power: .19,
          warp(p, a, t, row) { if (half) p.x = x + (p.x - x - Math.sign(x) * row[3]) * .5; }
        });
        put(c, mid, "Brick" + j + i, g, mat);
        for (let k = 0; k < (detailed ? 5 : 1); k++) {
          const cx = half ? x * .883 : x, drift = (rand() - .5) * (half ? .145 : .362);
          put(c, top, "Aggregate" + j + i + k, oval(c, [cx + drift, dy + .009, z + (rand() - .5) * .155],
            [.012 + rand() * .015, .004, .009], 8), fired[(i + j + k) % 4]);
        }
      }
    }
    return;
  }
  const greens = ["#638536", "#9ca740", "#3d6b3e", "#707e37"].map(v => finish(c, v, "fabric"));
  const stone = ["#807976", "#948e7e", "#9a8c7c", "#736f69"].map(v => finish(c, v, "stone"));
  const grid = forest ? 8 : 6, pitch = 2 / grid;
  for (let i = 0; i < grid; i++) for (let j = 0; j < grid; j++) {
    const x = -1 + (i + .5) * pitch, z = -1 + (j + .5) * pitch, key = i + "_" + j;
    const r = pitch * (forest ? .06 + rand() * .26 : .456), height = r * (.38 + rand() * .19);
    const rows = [[-.012, .89], [.013, .99], [height * .78, .92], [height, .79], [height * 1.07, .53]];
    const phase = rand() * 2 * Math.PI;
    const cobble = loftClosed(c, rows.map(([h, f]) => [x, h, z, r * f, r * f]), detailed ? 24 : 12, {
      power: forest ? .83 : .5, warp(p, a, t) {
        p.y += .006 * t * Math.sin(3 * a + phase);
        p.x += r * .049 * Math.sin(5 * a + phase);
        p.z += r * .043 * Math.cos(4 * a + phase);
      }
    });
    put(c, mid, "Stone" + key, cobble, stone[Math.floor(rand() * stone.length)]);
    if (forest) {
      const leaf = loftRibbon(c, [[x - .089, .004, z - .068, .005, .003], [x - .03, .039, z - .016, .036, .005],
        [x + .045, .051, z + .029, .031, .004], [x + .099, .014, z + .072, .003, .002]], [0, 0, 1]);
      put(c, top, "Leaf" + key, leaf, finish(c, i % 2 ? "#aa5d23" : "#d39735", "fabric"));
    }
    const plants = detailed ? 12 : 4;
    for (let k = 0; k < plants; k++) {
      const a = phase + 2 * Math.PI * k / plants, dx = Math.cos(a), dz = Math.sin(a);
      const px = x + dx * pitch * .392, pz = z + dz * pitch * .392;
      const h = (forest ? .08 : .046) + rand() * .058;
      const tuft = loftRibbon(c, [[px, -.006, pz, .011, .006], [px + dx * .009, h * .62, pz + dz * .009, .01, .004],
        [px + dx * .018, h, pz + dz * .018, .001, .001]], [-dz, 0, dx], 6, 2);
      put(c, top, "Moss" + key + "_" + k, tuft, greens[Math.floor(rand() * greens.length)]);
    }
  }
}
