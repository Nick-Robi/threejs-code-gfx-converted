function buildFlagshipCategory(c) {
  const { spec, palette, detailed, assembly, T } = c;
  const gothic = spec.preset === "gothic_sanctuary", modern = spec.preset === "modern_atelier";
  const cyber = spec.preset === "cyber_shrine", pavilion = !modern && !gothic;
  const level = gothic ? 5.6 : modern ? 3.7 : 3.3;
  const stone = finish(c, modern ? "#e4dbc9" : "#737685", "stone");
  const dark = finish(c, "#202333", "metal"), bronze = finish(c, palette.accent, "metal");
  const frame = finish(c, cyber ? "#9d263d" : pavilion ? "#853e27" : palette.primary, "paint");
  const roof = finish(c, palette.primary, "metal"), panels = finish(c, palette.secondary, "stone");
  const glass = finish(c, modern ? "#386277" : gothic ? "#544492" : "#ffcf8d", "paint");
  const glow = finish(c, cyber ? "#57ffec" : "#ffae61", "glow");
  const warm = finish(c, "#ffb254", "glow"), timber = finish(c, "#723229", "matte");
  const floor = part(c, "Floor"), walls = part(c, "Facade"), eaves = part(c, "Roof");
  const door = part(c, "Door_Main", [-.87, .64, 2.33]), lights = part(c, "Lanterns");
  const box = (group, name, at, size, mat) => put(c, group, name, bevel(c, at, size, .1, 16), mat);
  const column = (group, name, x, z, rows, mat, n = 16) =>
    put(c, group, name, loftClosed(c, rows.map(([y, r]) => [x, y, z, r, r]), n), mat);
  const beam = (group, name, points, radius, mat, axis = [0, 0, 1]) =>
    put(c, group, name, loftRibbon(c, points.map(v => [...v, radius, radius]), axis, 8, points.length > 10 ? 1 : detailed ? 4 : 2), mat);
  const bounce = [];
  function anchor(name, x, y, z, color, intensity) {
    const node = new T.Object3D();
    node.name = "Afterlight_" + name;
    node.position.set(x, y, z);
    node.userData.afterlight = { color, intensity, radius: 2.7, kind: "bounce" };
    lights.add(node);
    bounce.push(node.name);
  }
  assembly.userData.afterlight = { anchors: bounce };
  box(floor, "Plinth", [0, .22, 0], [8.95, .44, 6.54], stone);
  box(floor, "ShadowReveal", [0, .46, 0], [8.75, .14, 6.36], dark);
  box(floor, "Terrace", [0, .56, 0], [9.12, .14, 6.68], panels);
  for (let i = 0; i < 4; i++) {
    box(floor, "Step" + i, [0, .078 * (i + 1), 4.35 - .32 * i], [4.2 - .13 * i, .156 * (i + 1), .72], stone);
    if (cyber) {
      const height = .156 * (i + 1), span = 4.24 - .13 * i;
      for (let j = -2; j <= 2; j++) box(floor, "Tread" + i + "_" + j,
        [j * span / 5, height, 4.49 - .32 * i], [span / 5 - .012, .045, .49], panels);
      for (const d of [-1, 1]) box(floor, "Cheek" + d + i, [d * 2.21, height * .5, 4.36 - .32 * i],
        [.28, height + .19, .71], dark);
    }
    if (detailed) box(floor, "Nosing" + i, [0, .156 * (i + 1) - .035, 4.706 - .32 * i], [4.05 - .13 * i, .033, .025], bronze);
  }
  box(walls, "RearWall", [0, (level + .62) / 2, -2.23], [7.14, level - .62, .22], panels);
  if (cyber) {
    box(walls, "RearCornice", [0, level - .15, -2.39], [7.74, .24, .36], frame);
    box(walls, "RearDrip", [0, level - .27, -2.51], [7.78, .053, .16], bronze);
    box(walls, "RearSill", [0, .81, -2.39], [7.18, .22, .24], dark);
    for (let i = -8; i <= 8; i++) {
      const post = i % 4 === 0;
      box(walls, "RearLattice" + i, [i * .438, 1.95, -2.38], [post ? .132 : .056, 2.26, post ? .22 : .123], post ? frame : timber);
      if (post) box(walls, "RearInlay" + i, [i * .438, 1.96, -2.491], [.023, 1.81, .014], bronze);
    }
    for (const h of [.98, 1.34, 2.54, 2.91]) box(walls, "Rail" + h, [0, h, -2.414], [7.12, .062, .12], frame);
    for (let i = -2; i < 2; i++) {
      const cx = (i + .5) * 1.752;
      box(walls, "RearScreen" + i, [cx, 1.95, -2.349], [1.62, 2.11, .036], glass);
      for (const d of [-1, 1]) beam(walls, "RearCrest" + i + d, [[cx, 1.36, -2.466],
        [cx + .479 * d, 1.94, -2.466], [cx, 2.52, -2.466]], .033, bronze);
      box(walls, "RearLight" + i, [cx, 2.965, -2.43], [1.48, .022, .063], glow);
    }
  }
  const doorway = level - .87;
  box(door, "InsetLeaf", [.87, doorway * .5, 0], [1.74, doorway, .16], frame);
  box(door, "InnerPanel", [.87, doorway * .5, .086], [1.45, doorway - .32, .064], dark);
  for (const d of [-1, 1]) {
    const x = d * 2.27;
    box(walls, "Sidelight" + d, [x, (level + .62) * .5, 2.17], [2.66, level - .62, .12], glass);
    box(walls, "Return" + d, [d * 3.52, (level + .62) / 2, 0], [.17, level - .62, 4.44], modern ? glass : panels);
    for (let i = 0; i <= 6; i++) {
      const u = d * (.975 + i * .433);
      box(walls, "Mullion" + d + "_" + i, [u, (level + .62) * .5, 2.29], [.074, level - .62, .16], frame);
      box(walls, "Fin" + d + "_" + i, [d * 3.59, (level + .62) / 2, i * .72 - 2.16], [.21, level - .62, .086], frame);
    }
    for (let i = 0; i <= (detailed ? 5 : 2); i++) {
      box(walls, "Transom" + d + "_" + i, [x, .72 + (level - .82) * i / (detailed ? 5 : 2), 2.28], [2.71, .062, .15], dark);
    }
    for (const z of [-2.69, 2.69]) {
      const name = "Pier" + d + z, px = d * 3.9;
      column(walls, name, px, z, [[.61, .29], [.87, .29], [1, .19], [level - .38, .15], [level - .25, .22], [level, .28]], frame);
      for (const h of [.94, level - .22]) column(walls, "Collar" + name + h, px, z, [[h, .235], [h + .085, .235]], bronze);
    }
    box(door, "Stile" + d, [.87 + d * .55, doorway * .5, .13], [.072, doorway - .4, .064], bronze);
    put(c, door, "Handle" + d, oval(c, [.87 + d * .22, 1.12, .16], [.074, .11, .085]), bronze);
    if (cyber) {
      const x = d * 2.53, z = 3.03;
      column(lights, "StoneLamp" + d, x, z, [[.6, .26], [.73, .26], [.78, .17], [1.03, .15], [1.09, .27]], stone, 8);
      column(lights, "Amber" + d, x, z, [[1.08, .18], [1.46, .18]], warm, 8);
      column(lights, "LanternCap" + d, x, z, [[1.44, .29], [1.49, .32], [1.63, .11], [1.72, .042]], dark, 8);
      for (const a of [-1, 1]) for (const b of [-1, 1]) box(lights, "Cage" + d + a + b,
        [x + a * .135, 1.27, z + b * .135], [.028, .38, .028], bronze);
      anchor("Stair" + d, x, 1.27, z, "#ffbb68", 2.1);
    }
    const lampX = d * 1.48;
    column(lights, "Glass" + d, lampX, 2.78, [[level - 1, .113], [level - .85, .18], [level - .51, .18], [level - .42, .11]], glow);
    column(lights, "Hanger" + d, lampX, 2.78, [[level - .51, .215], [level - .4, .18], [level - .35, .028], [level, .027]], bronze);
    anchor("Porch" + d, lampX, level - .71, 2.99, cyber ? "#5cfff9" : "#ffc58b", 4.2);
  }
  box(walls, "Lintel", [0, level - .085, 2.33], [7.73, .28, .42], frame);
  box(eaves, "Soffit", [0, level, 0], [8.68, .24, 6.06], dark);
  if (pavilion) {
    const tiers = cyber ? 2 : 1;
    for (let i = 0; i < tiers; i++) {
      const at = level + i * 1.74, w = 4.93 - 1.26 * i, z = 3.65 - .91 * i;
      const profile = [[0, .97], [.14, 1], [.24, .96], [.36, .78], [.65, .57], [1.17, .35], [1.43, .25]];
      const rows = smoothRows(profile.map(([h, r]) => [0, at + h, 0, w * r, z * r]), detailed ? 3 : 2);
      const lift = (f, t) => .53 * (1 - t) ** 3 * f ** 4;
      const edge = (face, f, row, t) => {
        const [, y,, rx, rz] = row, d = face < 2 ? 1 : -1, r = (1 + f ** 18) ** (-1 / 18);
        return [d * rx * r * (face % 2 ? 1 : f), y + lift(f, t), d * rz * r * (face % 2 ? -f : 1)];
      };
      const n = detailed ? 12 : 7;
      put(c, eaves, "SweptRoof" + i, loftClosed(c, rows, 8 * n, {
        warp(p, a, t, row) {
          const u = 2 * a / Math.PI, side = Math.floor(u);
          p.fromArray(edge(side, (u - side) * 2 - 1, row, t));
        }
      }), roof);
      for (let face = 0; face < 4; face++) {
        const key = i + "_" + face, axis = face % 2 ? [0, 0, 1] : [1, 0, 0];
        const across = f => rows.slice(1).map((row, k) => edge(face, f, row, (k + 1) / (rows.length - 1)));
        for (let j = 1 - n; j < n; j++) {
          const path = across(j / n).map(([x, y, z], k) => {
            const r = (.047 - .009 * i) * (1 - .52 * k / rows.length);
            return [x, y + .014, z, r, r * (1 + .17 * (k % 3))];
          });
          put(c, eaves, "Kawara_" + key + "_" + j, loftClosed(c, path, 6, { across: axis }), dark);
        }
        const ridge = across(1);
        put(c, eaves, "Sumimune_" + key, loftClosed(c, ridge.map(([x, y, z]) =>
          [x, y + .05, z, .091, .12]), 10, { across: axis }), dark);
        const cap = ridge[0];
        put(c, eaves, "Onigawara_" + key, oval(c, [cap[0], cap[1] + .085, cap[2]], [.12, .16, .12], 10), bronze);
        const band = (width, height) => Array.from({ length: 2 * n + 1 }, (_, j) =>
          edge(face, j / n - 1, [0, at + height, 0, w * width, z * width], .028));
        beam(eaves, "Fascia_" + key, band(.981, .027), .078, timber, [0, 1, 0]);
        beam(eaves, "EaveLight_" + key, band(.99, -.039), .026, cyber ? glow : bronze, [0, 1, 0]);
        if (!i) for (const f of [-.79, 0, .79]) {
          const [x,, pz] = edge(face, f, [0, at, 0, 3.9, 2.69], 0);
          for (let k = 0; k < 3; k++) {
            const span = .42 + k * .29;
            const size = (k + face) % 2 ? [.23, .13, span] : [span, .13, .23];
            box(eaves, "Tokyo_" + key + "_" + f + k, [x, at - .32 + k * .125, pz], size, k === 1 ? frame : timber);
          }
        }
      }
      box(eaves, "Crown" + i, [0, at + 1.53, 0], [w * .73, .47, z * .58], frame);
      box(eaves, "Cornice" + i, [0, at + 1.74, 0], [w * .77, .1, z * .62], bronze);
    }
    column(eaves, "Finial", 0, 0, [[level + 1.74 * tiers - .1, .24], [level + 1.74 * tiers + .14, .19],
      [level + 1.74 * tiers + .8, .033]], bronze);
  } else if (gothic) {
    put(c, eaves, "Nave", loftClosed(c, [[0, level, 0, 4.36, 3.09], [0, level + 3.4, 0, .18, 3.09]], 24, { power: .1 }), roof);
    for (const d of [-1, 1]) {
      column(eaves, "Spire" + d, 3.86 * d, 2.68, [[level, .64], [level + 1.8, .57], [level + 2, .68], [level + 4.7, .048]], dark, 8);
      for (let j = 0; j < 3; j++) {
        const x = 1.1 + j * .13;
        beam(walls, "Archivolt" + d + j, [[d * x, .64, 2.59], [d * x, 3.47, 2.59],
          [d * x * .79, 4.2, 2.59], [0, 5.06 + .16 * j, 2.59]], .095, stone);
      }
    }
    for (let j = 0; j < 12; j++) {
      const a = Math.PI * j / 6;
      beam(eaves, "Rose" + j, [[0, 6.88, 3.059], [Math.sin(a) * .95, 6.88 + Math.cos(a) * .95, 3.059]], .053, bronze);
    }
  } else {
    box(eaves, "Cantilever", [.36, level + .25, 0], [9.91, .42, 6.88], stone);
    box(eaves, "Clerestory", [-1.56, level + .89, -.45], [4.6, 1.04, 4.65], glass);
    box(eaves, "FloatingCornice", [-1.56, level + 1.45, -.45], [5.11, .18, 5.11], panels);
    for (let i = 0; i < 14; i++) box(eaves, "Louver" + i, [-3.76 + i * .34, level + .98, 1.94], [.082, .99, .32], frame);
  }
  anchor("Interior", 0, 2.4, -.36, palette.accent, 3);
}
