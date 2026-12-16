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
  const floor = part(c, "Floor"), walls = part(c, "Facade"), eaves = part(c, "Roof");
  const door = part(c, "Door_Main", [-.87, .62, 2.33]), lights = part(c, "Lanterns");
  const box = (group, name, at, size, mat) => put(c, group, name, bevel(c, at, size, .1, 16), mat);
  const column = (group, name, x, z, rows, mat, n = 16) =>
    put(c, group, name, loftClosed(c, rows.map(([y, r]) => [x, y, z, r, r]), n), mat);
  const beam = (group, name, points, radius, mat, axis = [0, 0, 1]) =>
    put(c, group, name, loftRibbon(c, points.map(v => [...v, radius, radius]), axis, 8), mat);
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
    if (detailed) box(floor, "Nosing" + i, [0, .156 * (i + 1) - .035, 4.706 - .32 * i], [4.05 - .13 * i, .033, .025], bronze);
  }
  box(walls, "RearWall", [0, (level + .62) / 2, -2.23], [7.14, level - .62, .22], panels);
  const doorway = level - .85;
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
      const warp = (p, a, t) => { p.y += .5 * (1 - t) ** 3 * Math.sin(2 * a) ** 4; };
      const rows = profile.map(([h, r]) => [0, at + h, 0, w * r, z * r]);
      put(c, eaves, "SweptRoof" + i, loftClosed(c, smoothRows(rows, detailed ? 4 : 2), detailed ? 96 : 48, { power: .27, warp }), roof);
      put(c, eaves, "Fascia" + i, loftClosed(c, [[0, at + .06, 0, w, z], [0, at + .145, 0, w * 1.01, z * 1.01]],
        64, { power: .27, warp: (p, a) => { p.y += .43 * Math.sin(2 * a) ** 4; } }), cyber ? glow : bronze);
      box(eaves, "Crown" + i, [0, at + 1.53, 0], [w * .73, .47, z * .58], frame);
      for (const d of [-1, 1]) {
        const n = detailed ? 12 : 5;
        for (let j = -n; j <= n; j++) {
          const f = j / n;
          const path = profile.slice(1).map(([h, r], k) => [w * f * r * .85, at + h + .23 * (1 - (k + 1) / 6) ** 3 * f ** 6, d * z * r]);
          beam(eaves, "TileRoll" + [i, d, j].join("_"), path, .042, dark, [1, 0, 0]);
        }
      }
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
