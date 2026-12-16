function buildFlagshipCategory(c) {
  const { T, palette } = c;
  c.mix = (color, slot, amount) => {
    const target = new T.Color(palette[slot]).convertLinearToSRGB();
    const shade = new T.Color(color).convertLinearToSRGB().lerp(target, amount).convertSRGBToLinear();
    return "#" + shade.getHexString();
  };
  c.lush = c.spec.world_variant === "overgrown";
  layTile(c);
  const edges = new Map(), n = new T.Vector3();
  c.assembly.traverse(mesh => {
    if (!mesh.isMesh) return;
    const { position, normal } = mesh.geometry.attributes;
    for (let i = 0; i < position.count; i++) {
      const x = position.getX(i), y = position.getY(i), z = position.getZ(i);
      if (Math.max(Math.abs(x), Math.abs(z)) < 1 - 1e-6) continue;
      const key = [x, y, z].map(v => Math.abs(v) >= 1 - 1e-6 ? 1e6 : Math.round(v * 1e6)).join("/");
      if (!edges.has(key)) edges.set(key, { sum: new T.Vector3(), entries: [] });
      const { sum, entries } = edges.get(key);
      sum.add(n.fromBufferAttribute(normal, i));
      entries.push([normal, i]);
    }
  });
  for (const { sum, entries } of edges.values()) {
    if (sum.lengthSq() < 1e-8) sum.set(0, 1, 0);
    sum.normalize();
    for (const [normal, i] of entries) normal.setXYZ(i, sum.x, sum.y, sum.z);
  }
}

function layTile(c) {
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
    finish(c, c.mix(brick ? "#c4a484" : forest ? "#361e13" : "#14191b", "secondary",
      brick ? .54 : spec.world_variant === "winter" ? .42 : .17), brick || forest ? "stone" : "mortar");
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
    const fired = ["#b35839", "#8e382e", "#ce7853", "#a64b32"].map(v => finish(c, c.mix(v, "primary", .53), "stone"));
    const aggregate = finish(c, c.mix("#c4906c", "accent", .76), c.lush ? "felt" : "stone");
    for (let j = 0; j < 8; j++) {
      const z = -.875 + j * .25;
      for (let i = 0; i < 4 + j % 2; i++) {
        const x = -1 + i * .5 + (j % 2 ? 0 : .25), mat = fired[(i % 4 + j * 3) % 4];
        const half = Math.abs(x) === 1, dy = .059 + .006 * Math.sin(j * 4 + i % 4);
        const rows = [[-.008, .23, .105], [.018, .239, .115], [dy, .238, .115], [dy + .01, .228, .103]];
        const g = loftClosed(c, rows.map(([h, w, r]) => [x, h, z, w, r]), 16, { power: .19,
          warp(p) { if (half) p.x = Math.sign(x) * Math.min(1, Math.abs(p.x)); }
        });
        put(c, mid, "Brick" + j + i, g, mat);
        if (c.lush) put(c, top, "Moss" + j + i, oval(c, [half ? x * .88 : x, .038, z + .111],
          [half ? .098 : .17, .026, .013], 12), aggregate);
        for (let k = 0; k < (detailed ? 5 : 1); k++) {
          const cx = half ? x * .883 : x, drift = (rand() - .5) * (half ? .145 : .362);
          put(c, top, "Aggregate" + j + i + k, oval(c, [cx + drift, dy + .009, z + (rand() - .5) * .155],
            [.012 + rand() * .015, .004, .009], 8), k % 2 ? fired[(i + j + k) % 4] : aggregate);
        }
      }
    }
    return;
  }
  if (!forest) return runningBond(c, mid, top);
  const greens = ["#638536", "#9ca740", "#3d6b3e", "#707e37"].map(v => finish(c, c.mix(v, "accent", .44), "fabric"));
  const stone = ["#807976", "#948e7e", "#9a8c7c", "#736f69"].map(v => finish(c, c.mix(v, "primary", .54), "stone"));
  const grid = 8, pitch = 2 / grid;
  for (let i = 0; i < grid; i++) for (let j = 0; j < grid; j++) {
    const x = -1 + (i + .5) * pitch, z = -1 + (j + .5) * pitch, key = i + "_" + j;
    const r = pitch * (.06 + rand() * .26), height = r * (.38 + rand() * .19);
    const rows = [[-.012, .89], [.013, .99], [height * .78, .92], [height, .79], [height * 1.07, .53]];
    const phase = rand() * 2 * Math.PI;
    const cobble = loftClosed(c, rows.map(([h, f]) => [x, h, z, r * f, r * f]), detailed ? 24 : 12, {
      power: .83, warp(p, a, t) {
        p.y += .006 * t * Math.sin(3 * a + phase);
        p.x += r * .049 * Math.sin(5 * a + phase);
        p.z += r * .043 * Math.cos(4 * a + phase);
      }
    });
    put(c, mid, "Stone" + key, cobble, stone[Math.floor(rand() * stone.length)]);
    const leaf = loftRibbon(c, [[x - .089, .004, z - .068, .005, .003], [x - .03, .039, z - .016, .036, .005],
      [x + .045, .051, z + .029, .031, .004], [x + .099, .014, z + .072, .003, .002]], [0, 0, 1]);
    put(c, top, "Leaf" + key, leaf, finish(c, c.mix(i % 2 ? "#aa5d23" : "#d39735", "accent", .38), "fabric"));
    const plants = (detailed ? 12 : 4) + (c.lush ? 4 : 0);
    for (let k = 0; k < plants; k++) {
      const a = phase + 2 * Math.PI * k / plants, dx = Math.cos(a), dz = Math.sin(a);
      const px = x + dx * pitch * .392, pz = z + dz * pitch * .392;
      const h = .08 + rand() * .058;
      const tuft = loftRibbon(c, [[px, -.006, pz, .011, .006], [px + dx * .009, h * .62, pz + dz * .009, .01, .004],
        [px + dx * .018, h, pz + dz * .018, .001, .001]], [-dz, 0, dx], 6, 2);
      put(c, top, "Moss" + key + "_" + k, tuft, greens[Math.floor(rand() * greens.length)]);
    }
  }
}

function runningBond(c, mid, top) {
  const { detailed, rand } = c;
  const rock = ["#616462", "#55585b", "#796e64", "#6b7373", "#53545b", "#887f71", "#454c50"]
    .map(color => finish(c, c.mix(color, "primary", .55), "wet"));
  const greens = ["#45602c", "#697e39", "#8c9947", "#374d29"].map(color => finish(c, c.mix(color, "accent", .46), "felt"));
  const grit = ["#796b58", "#433d37"].map(color => finish(c, c.mix(color, "secondary", .22), "stone"));
  const courses = [-1, -.737, -.423, -.161, .159, .416, .732, 1];
  const line = (j, x) => courses[j] + (j === 0 || j === courses.length - 1 ? 0 :
    .016 * Math.sin(Math.PI * (2 * x + j * .63)) + .008 * Math.cos(Math.PI * (5 * x - j * .47)));
  const clusters = new Map();
  function tuft(g, material, label) {
    if (!clusters.has(material)) clusters.set(material, { label, position: [], normal: [], uv: [], indices: [] });
    const batch = clusters.get(material), base = batch.position.length / 3;
    for (const attr of ["position", "normal", "uv"]) batch[attr].push(...g.attributes[attr].array);
    for (const i of g.index.array) batch.indices.push(base + i);
  }
  function crevice(x, z, vertical) {
    const grassy = rand() < (c.lush ? .91 : .68), count = grassy ? 6 : 3;
    const color = Math.floor(rand() * greens.length);
    for (let k = 0; k < count; k++) {
      const t = (k / count - .5) * (grassy ? .116 : .075), offset = (rand() - .5) * .017;
      const px = x + (vertical ? offset : t), pz = z + (vertical ? t : offset);
      const r = grassy ? .021 + .016 * rand() : .006 + .009 * rand();
      const h = grassy ? r * (.36 + rand() * .18) : r * .65;
      const length = r * ((grassy ? 1.55 : .86) + .36 * rand()), width = r * ((c.lush ? .95 : .61) + .4 * rand());
      if (!detailed && k % 2) continue;
      if (Math.max(Math.abs(px), Math.abs(pz)) + Math.max(length, width) * 1.16 >= 1) continue;
      const shape = oval(c, [px, h * .82, pz], [vertical ? width : length, h, vertical ? length : width], detailed ? 9 : 7, {
        warp(p, a) {
          const ripple = .095 * Math.sin(3 * a + k) + .059 * Math.cos(4 * a);
          p.x += (p.x - px) * ripple;
          p.z -= (p.z - pz) * ripple;
          p.y += h * ripple;
        }
      });
      const material = grassy ? greens[(color + k % 2) % greens.length] : grit[k % 2];
      tuft(shape, material, grassy ? "Moss" : "Pebble");
    }
  }
  for (let j = 0; j + 1 < courses.length; j++) {
    const count = [5, 4, 6, 5, 5, 4, 6][j], split = j % 2 === 1, pitch = 2 / count;
    const center = -1 + (split ? 0 : pitch / 2);
    const joints = Array.from({ length: count }, (_, i) => center + pitch * (i + .5 + (rand() - .5) * .39));
    if (!split) joints[count - 1] = 1;
    if (split) joints[count - 1] = -joints[0];
    for (let i = 0; i < count; i++) {
      const left = i ? joints[i - 1] : joints[count - 1] - 2, right = joints[i];
      const x = (left + right) * .5, half = split && !i;
      const z = (line(j, x) + line(j + 1, x)) / 2;
      const key = j + "_" + i, phase = rand() * Math.PI * 2;
      const w = (right - left) / 2 - .018, height = .054 + rand() * .042;
      const sides = detailed ? 32 : 16, power = .36 + rand() * .25;
      const rows = [[-.012, .93], [.013, 1], [height * .65, .975], [height * .87, .89],
        [height * .98, .72], [height * 1.033, .47], [height * 1.05, .22]].map(([y, r]) => [x, y, z, w * r, r]);
      const stone = rock[Math.floor(rand() * rock.length)];
      for (const shift of half ? [0, 2] : [0]) {
        const g = loftClosed(c, rows, sides, { power, warp(p, a, t, row) {
          const u = (p.x - x) / row[3], v = (p.z - z) / row[4];
          const side = half && (shift ? u > 0 : u < 0) ? 0 : u;
          const relief = ease((row[4] - .22) / .72);
          const cut = relief * (.048 * Math.sin(6 * v + 3 * side + phase) + .026 * Math.sin(8 * side - phase));
          const px = x + side * row[3] * (1 + cut);
          const low = line(j, px), high = line(j + 1, px);
          p.x = px + shift;
          p.z = (low + high) / 2 + (.5 * (high - low) - .018) * v * row[4] * (1 - cut);
          p.y += t * relief * (.006 * Math.sin(4 * side + phase + v) + .003 * Math.cos(5 * v - phase));
          p.y += ease(2 * t) * .006 * (px - x) / w;
        } });
        const { uv, position, normal } = g.attributes;
        const depth = (line(j + 1, x) - line(j, x)) / 2 - .018;
        const n = new c.T.Vector3(), dome = new c.T.Vector3();
        for (let k = 0; k < uv.count; k++) {
          const dx = position.getX(k) - shift - x, dz = position.getZ(k) - z;
          uv.setXY(k, .5 + 1.32 * dx, .5 + 1.88 * dz);
          const blend = ease((position.getY(k) / height - .78) / .22);
          if (!blend) continue;
          dome.set((.28 * height * dx / w - .006) / w, 1, .28 * height * dz / (depth * depth)).normalize();
          n.fromBufferAttribute(normal, k).lerp(dome, blend).normalize();
          normal.setXYZ(k, n.x, n.y, n.z);
        }
        put(c, mid, "Stone" + key + (shift ? "_Wrap" : ""), g, stone);
      }
      crevice(right, (line(j, right) + line(j + 1, right)) * .5, true);
      for (const f of [.21, .57, .86]) {
        const at = left + (right - left) * f, px = at < -1 ? at + 2 : at;
        if (j) crevice(px, line(j, px), false);
      }
    }
  }
  for (const [mat, batch] of clusters) {
    const g = new c.T.BufferGeometry();
    for (const attr of ["position", "normal", "uv"]) {
      g.setAttribute(attr, new c.T.Float32BufferAttribute(batch[attr], attr === "uv" ? 2 : 3));
    }
    put(c, top, batch.label + "_" + mat.color.getHexString(), g.setIndex(batch.indices), mat);
  }
}
