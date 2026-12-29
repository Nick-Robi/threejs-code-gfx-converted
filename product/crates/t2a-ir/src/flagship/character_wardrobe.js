function dressCharacter(c) {
  const { palette, physics, assembly } = c;
  c.cloth = finish(c, palette.primary, physics.cloth_preset === "denim" ? "denim" : "fabric");
  c.lining = finish(c, palette.secondary, "fabric");
  c.trim = finish(c, palette.accent, "paint");
  c.hide = finish(c, "#292d42", "fabric");
  c.buckle = finish(c, "#d8c7a6", "metal");
  c.clad = (group, name, geometry, material, weight) => put(c, group, name, geometry, material, weight);
  c.garment = (name, layer, anchor) => {
    const root = part(c, name);
    const parameter = { silk: [.05, .81, .08], cotton: [.18, .83, .16], denim: [.52, .95, .23],
      leather: [.72, .98, .25], pleated: [.38, .9, .18] }[physics.cloth_preset];
    root.userData.t2aNedoCloth = { layer, preset: physics.cloth_preset, pinBone: anchor, weldSeams: true,
      particleAttributes: ["weight", "bend", "stretch", "damping"], hemReinforcement: 1.6, parameters: parameter };
    assembly.userData.t2aPhysics.cloth.garments.push(root.name);
    return root;
  };
  dressUpper(c);
  dressLower(c);
  dressDetails(c);
  assembly.traverse(node => {
    const meta = node.parent?.userData.t2aNedoCloth;
    if (!meta || !node.isMesh) return;
    const g = node.geometry, attr = g.attributes.position;
    g.computeBoundingBox();
    const min = g.boundingBox.min.y, max = g.boundingBox.max.y, values = [];
    const [bend, stretch, damping] = meta.parameters;
    for (let i = 0; i < attr.count; i++) {
      const t = (max - attr.getY(i)) / (max - min);
      values.push(ease(t * 2.8), bend * (t > .92 ? meta.hemReinforcement : 1), stretch, damping);
    }
    g.setAttribute("nedo", new c.T.Float32BufferAttribute(values, 4));
    node.userData.t2aNedoCloth = { ...meta, collisionBounds: [min - .15, max + .15] };
  });
}

function fabricPanel(c, rows, start, end, thickness, wave = 0) {
  return loftClosed(c, smoothRows(rows, c.detailed ? 2 : 1), end - start < .45 ? 12 : c.detailed ? 32 : 24, {
    strip: true,
    warp(p, a, t, row) {
      const phi = start + (end - start) * (.5 - .5 * Math.cos(a));
      const offset = thickness * Math.sin(a) + wave * Math.sin(13 * phi + t) * (1 - t);
      p.x = row[0] + Math.sin(phi) * (row[3] + offset);
      p.z = row[2] + Math.cos(phi) * (row[4] + offset);
    }
  });
}

function dressUpper(c) {
  const { y, w, shoulder, detailed, cloth, lining, trim, hide, buckle, clad, trunkWeight } = c;
  const top = c.garment("Top", "fitted", "UpperChest"), crop = w.top === "tactical_crop";
  const jacket = w.top === "tech_jacket", armor = w.top === "cuirass", blazer = w.top === "blazer";
  const tailored = blazer && c.real;
  const base = armor ? finish(c, c.palette.primary, "metal") : crop || blazer ? lining : cloth;
  const rows = c.torso(crop ? 1160 : 1042, 1404, armor ? 15 : 10);
  const exposed = crop || w.outerwear === "off_shoulder_jacket";
  clad(top, w.top, loftClosed(c, smoothRows(rows, detailed ? 2 : 1), exposed && !detailed ? 24 : 32, {
    shell: 3, cut: (height, u) => height > y(1307) && height < y(exposed ? 1404 : 1390)
      && Math.abs(Math.sin(2 * Math.PI * u)) > (exposed ? .57 : .83),
    warp(p, a) {
      if (exposed) return;
      const flank = ease((Math.abs(Math.sin(a)) - .36) * 2);
      const height = p.y / y(1), rise = ease((height - 1376) / 14);
      const gusset = flank * ease((height - 1262) / 45) * (1 - ease((height - 1307) / 43));
      p.y += y(12 * gusset * Math.abs(Math.cos(a)));
      p.z += 16 * gusset * Math.cos(a);
      const pad = ease((height - 1306) / 39) * (1 - ease((height - 1376) / 28));
      const taper = tailored ? 1 - .32 * ease(Math.abs(p.x) / shoulder) : 1;
      p.z += 39 * Math.cos(a) * flank * pad * taper;
      p.y += y(21 * rise * flank * taper * (1 - ease((height - 1390) / 14)));
    }
  }), base, trunkWeight);
  const hem = rows[0];
  clad(top, "RibbedHem", loftClosed(c, [0, 1].map(i => [0, hem[1] + y(i * 17 + (crop ? 0 : 15)), hem[2], hem[3] + 7 + i * 4,
    hem[4] + 5 + i * 3]), 22, { shell: 3 }), hide, trunkWeight);
  const topLine = (name, points, mat, width = 4) => clad(top, name,
    loftRibbon(c, points.map(([x, h, z]) => [x, y(h), z, width, 2.4]), [1, 0, 0]), mat, trunkWeight);
  const coat = w.outerwear !== "none" && c.garment("Outerwear", "loose", "UpperChest");
  const trench = w.outerwear === "trench_coat", cape = w.outerwear === "cape", vest = w.outerwear === "vest";
  if (coat) {
    const cropped = w.outerwear === "off_shoulder_jacket";
    const shell = c.torso(1108, 1307, cropped ? 41 : 35);
    if (cropped) {
      shell.unshift([0, y(1065), 2, 125 * c.waist + 28, 109]);
      shell[shell.length - 1][1] = y(1295);
      shell[shell.length - 1][4] += 16;
      shell.push([0, y(1305), -7, Math.max(c.armhole + 34, shell.at(-1)[3] - 8), 147]);
    } else if (!vest) {
      const radius = Math.max(214 * c.hip, 166 * c.waist, 166 * c.chest) + 41;
      shell.unshift([0, y(trench ? 657 : cape ? 721 : 818), -13, radius + 30, 200],
        [0, y(952), -8, radius, 168], [0, y(1042), 0, radius * .89, 142]);
    }
    const gap = cape ? 1.42 : vest ? .17 : cropped ? .4 : .65;
    if (cape || trench || vest) {
      shell.pop();
      const hood = w.top === "hoodie" ? 12 : 0;
      const shoulderRows = [[0, y(1253), -7, shell.at(-1)[3], 133], [0, y(1316), -8, c.armhole + 38, 134 + hood],
        [0, y(1376), -9, shoulder * .91 + 15, 125 + hood], [0, y(1404), -4, 71, 86]];
      clad(coat, "Mantle", fabricPanel(c, shoulderRows, 2.52, Math.PI * 2 - 2.52, 4, 2), cape ? cloth : hide, trunkWeight);
    }
    const weight = p => {
      if (p.y >= y(1110)) return trunkWeight(p);
      const prefix = p.x > 0 ? "CoatTail_L_" : "CoatTail_R_";
      return blendBands(p.y / y(1), [[706, prefix + 3], [840, prefix + 2], [976, prefix + 1], [1055, prefix + 0], [1110, "Spine"]]);
    };
    clad(coat, w.outerwear, fabricPanel(c, shell, gap, 2 * Math.PI - gap, 5, cropped ? 2 : 6), cape ? cloth : hide, weight);
    for (const { d, tag } of c.sides) {
      const path = shell.map(([x, h, z, rx, rz]) => [x + d * rx * Math.sin(gap), h, z + rz * Math.cos(gap), 5, 5]);
      if (cropped) {
        const roll = path.slice(2).map(([x, h, z], i) => [x + d * i * 8, h, z + 3, [6, 13, 22, 18, 7][i], 5]);
        clad(coat, "Fold_" + tag, loftRibbon(c, roll, [1, 0, 0], 8), cloth, weight);
      }
      clad(coat, "Piping_" + tag, loftRibbon(c, path), cape ? trim : buckle, weight);
    }
  }
  if (w.top === "hoodie") {
    clad(top, "Hood", oval(c, [0, y(1337), -111], [.41 * shoulder + 17, 39, 18]), cloth, "UpperChest");
  }
  if (jacket || armor || blazer) topLine("Fastening", rows.map(([, h, z,, rz]) => [0, Math.max(1057, h / y(1)), z + rz + 1]), hide, 3);
  for (const { d, tag, arm, armWeight } of c.sides) {
    if (crop || blazer || armor) {
      const tape = rows.filter(r => r[1] >= y(1212)).map(([, h, z, rx, rz], i) => {
        const f = [.05, .32, .54, .55, .46, .38, .49][i];
        const pad = exposed ? 0 : 25 * ease((f - .36) * 2) * ease((h / y(1) - 1307) / 43);
        return [d * rx * f, h / y(1), z + Math.sqrt(1 - f * f) * rz + pad + (blazer ? 6 : 4)];
      });
      topLine("Lapels_" + tag, tape, blazer ? cloth : hide, blazer ? 13 : 6);
    }
    if (w.top === "hoodie") topLine("Drawcord_" + tag, [[29 * d, 1393, 54], [32 * d, 1345, 80],
      [38 * d, 1282, 124]], lining, 2.4);
    if (detailed && (crop || jacket)) {
      const fastening = [[0, y(1203), 107, 8, 4], [d * 59 * c.chest, y(1204), 99, 8, 4],
        [d * 112 * c.chest, y(1214), 73, 8, 4]];
      clad(top, "Harness_" + tag, loftRibbon(c, fastening, [0, 1, 0]), hide, trunkWeight);
      clad(top, "Clasp_" + tag, bevel(c, [d * 34 * c.chest, y(1204), 107], [13, 22, 7]), buckle, trunkWeight);
    }
    const puff = coat && !cape && !vest;
    if (puff || !crop) {
      const dropped = puff && !trench;
      const sleeve = arm.slice(dropped ? 2 : 1).map(([x, h, z, a, b], i) => {
        const extra = dropped && !i ? 12 : puff ? Math.max(13, 19 - .85 * i + 2.5 * Math.sin(i * 4.1)) : armor ? 17 : 13;
        return [x, h, z, a + extra, b + extra];
      });
      const parent = puff ? coat : top;
      if (dropped) {
        const edge = c.armhole + 29;
        const drape = [[shoulder + 58, 1341, -50 * c.width, 6, 8], [shoulder + 44, 1321, -51 * c.width, 11, 18],
          [edge + 9, 1302, -61, 15, 22], [edge * .9, 1289, -73, 13, 23], [edge * .72, 1281, -69 - 19 * ease((181 * c.chest - shoulder + 35) / 74), 8, 11]];
        clad(coat, "DroppedShoulder_" + tag, loftRibbon(c, drape.map(([x, a, z, r, b]) =>
          [d * x, y(a), z, r, b]), [0, 0, 1], 16), hide, armWeight);
      }
      if (!dropped) sleeve.unshift([d * shoulder * .68, y(1358), -6, 76 + 24 * (c.width - 1), 94]);
      const sleeveRows = smoothRows(sleeve, detailed ? 2 : 1);
      const shell = loftClosed(c, sleeveRows, detailed ? 16 : 12, {
        across: [0, 1, 0], shell: 3,
        warp(p, a, t, row) {
          if (dropped && t < .125) p.x += d * (1 - ease(t * 8)) * (.26 * (p.y - row[1]) - 5 + .16 * Math.max(0, 148 * c.chest - shoulder));
          if (!dropped && t < .31) {
            const start = 1 - ease(t * 10);
            const underside = ease((y(1332) - p.y) / 45);
            const allowance = 11 + Math.max(0, 148 * c.chest - shoulder) * .57;
            p.x += d * (underside * (.32 * shoulder * start + allowance * (1 - ease(t / .31)))
              - start * .16 * shoulder * ease((p.y - y(1376)) / 49));
            p.y += start * (16 * underside - ((trench ? -1 : tailored ? 13 : 19) + 12 * (c.width - 1)) * ease((p.y - y(1379)) / 51));
            p.z += start * (p.z > 0 ? 38 : 29) * (p.z - row[2]) / 90 * ease((y(1357) - p.y) / 44);
          }
          if (tailored && !puff) p.y -= 3.5 * ease(t * 10) * (1 - ease((t - .2) * 4)) * ease((p.y - y(1376)) / 42);
          if (w.accessory === "choker_belt" && p.y > y(1380)) p.x = d * Math.max(61, d * p.x);
          if (!puff) return;
          const folds = Math.sin(56 * t + 3 * Math.sin(a + t * 10)) + .45 * Math.sin(92 * t + 2 * a);
          const relief = 1 + .028 * Math.sin(t * Math.PI) * folds;
          p.y = row[1] + (p.y - row[1]) * relief;
          p.z = row[2] + (p.z - row[2]) * relief * (trench ? 1 + .3 * ease((155 - shoulder) / 35) * (1 - ease(t / .3)) : 1);
        }
      });
      clad(parent, "Sleeve_" + tag, shell, puff ? hide : armor ? base : cloth, armWeight);
      if (detailed && puff) {
        const loop = [[255, 59], [262, 60], [280, 60], [285, 59]].map(([dx, a]) =>
          [d * (shoulder + dx), y(1364), -9, a * c.width, a * c.width]);
        clad(parent, "ArmBand_" + tag, loftClosed(c, loop, 24, { shell: 4, across: [0, 1, 0] }), cloth, armWeight);
        clad(parent, "ArmSnap_" + tag, bevel(c, [d * (shoulder + 268), y(1364), 55 * c.width], [22, 35, 8]), buckle, armWeight);
      }
      const last = sleeve[sleeve.length - 1];
      const cuff = [0, 1].map(i => [d * (shoulder + 491 + 27 * i), last[1], 0, last[3] + 6, last[4] + 6]);
      clad(parent, "Cuff_" + tag, loftRibbon(c, cuff, [0, 1, 0], 12, 1, 3), puff ? hide : lining, armWeight);
      if (detailed) clad(parent, "CuffStud_" + tag, oval(c, [cuff[0][0] + d * 10, last[1], last[4] + 5], [5, 6, 4], 8), buckle, armWeight);
    }
  }
}

function dressLower(c) {
  const { w, hip, width, waist, y, detailed, clad, cloth, lining, trim, hide, buckle } = c;
  const skirt = w.bottom.endsWith("skirt"), asym = w.bottom.startsWith("asymmetric"), shorts = w.bottom === "shorts";
  const bottom = c.garment("Bottom", skirt ? "loose" : "tailored", "Hips"), shoes = part(c, "Footwear");
  const belt = Math.max(141 * waist, 150 * hip) + 12, hem = Math.max(202 * hip + 8 * width, belt + 14);
  if (skirt) {
    const rows = [[796, hem, 151], [816, hem - 3, 146], [905, hem - 12, 139], [965, Math.max(182 * hip + 2, belt - 5), 129 + 6 * (width - 1)],
      [1018, belt + 5, 116], [1045, belt, 106]].map(([h, r, z]) => [0, y(h), 0, r, z]);
    const skirtWeight = p => {
      const tag = Math.abs(p.x) > Math.abs(p.z) * 1.42 ? p.x > 0 ? "L" : "R" : p.z > 0 ? "F" : "B";
      const key = "Skirt_" + tag + "_";
      return blendBands(p.y / y(1), [[806, key + 2], [928, key + 1], [992, key + 0], [1045, "Hips"]]);
    };
    const g = loftClosed(c, smoothRows(rows, detailed ? 2 : 1), detailed ? 64 : 48, {
      shell: 3,
      warp(p, a, t) {
        const fold = (1 - t) * (7 * Math.sin(16 * a) + 2 * Math.cos(32 * a));
        p.x += Math.sin(a) * fold;
        p.z += Math.cos(a) * fold;
        if (asym) p.y += y((1 - t) * (18 * Math.sin(a + .4) + 6 * Math.cos(3 * a)));
      }
    });
    clad(bottom, w.bottom, g, cloth, skirtWeight);
    if (asym) {
      const panel = rows.map(([x, h, z, rx, rz], i) => [x, h + y(32 - i * 7), z, rx + 18, rz + 18]);
      clad(bottom, "Overwrap", fabricPanel(c, panel, -1.13, .49, 3, 3), lining, skirtWeight);
      if (detailed) {
        const tabs = [[-.87, -.59], [-.42, -.16]];
        for (const [a, b] of tabs) {
          const facing = panel.slice(0, 4).map(([x, h, z, w, r], j) => [x, h + y(31 - j * 7), z, w + 8, r + 8]);
          clad(bottom, "Welt_" + a, fabricPanel(c, facing, a, b, 2, 1), lining, skirtWeight);
          for (const h of [874, 887]) {
            const arc = [a, (a + b) / 2, b].map(u => [(hem + 24) * Math.sin(u), y(h), 172 * Math.cos(u), 2.3, 2.2]);
            clad(bottom, "Signal_" + h + a, loftRibbon(c, arc, [0, 1, 0]), trim, skirtWeight);
          }
        }
        const beltPath = [[0, 1034, 146], [74, 1021, 139], [134, 1005, 113], [192, 988, 49]];
        clad(bottom, "BeltCord", loftRibbon(c, beltPath.map(([x, h, z]) =>
          [x * belt / 162, y(h), z, 5, 4]), [0, 1, 0]), trim, skirtWeight);
      }
      clad(bottom, "Sash", loftRibbon(c, [[-belt - 29, y(1024), 18, 15, 4], [-hem - 31, y(878), 12, 25, 5],
        [-hem - 39, y(686), 27, 17, 4], [-hem - 50, y(611), 14, 5, 2]]), cloth, skirtWeight);
    }
  } else {
    clad(bottom, "Yoke", loftClosed(c, [[0, y(827), -2, 202 * hip + 8, 122 * width + 15], [0, y(948), -9, 187 * hip, 127],
      [0, y(1045), 0, belt, 105]], 24, { shell: 3 }), cloth, "Hips");
  }
  clad(bottom, "Belt", loftClosed(c, [[0, y(1020), 4, belt + 24, 132], [0, y(1052), 4, belt + 12, 121]], 32, { shell: 3 }), hide, "Hips");
  clad(bottom, "Buckle", bevel(c, [0, y(1033), 134], [56, 36, 12]), buckle, "Hips");
  clad(bottom, "Enamel", bevel(c, [0, y(1033), 140], [38, 23, 6]), trim, "Hips");
  for (const { side, d, tag, leg, legWeight } of c.sides) {
    const shaft = ({ greaves: 480, combat_boots: 277, sneakers: 149 })[w.footwear] ?? 119;
    if (!skirt) {
      const cargo = w.bottom === "cargo_pants", extra = cargo ? 18 : 10;
      const pants = leg.slice(shorts ? 9 : cargo ? 1 : leg.findIndex(r => r[1] > y(shaft + 8)) - 1, -2).map(([x, h, z, a, b]) => [x, h, z, a + extra, b + (cargo ? 21 : 12)]);
      if (!shorts && !cargo) pants[0] = pants[shaft === 277 ? 1 : 0].map((v, j) => j === 1 ? y(shaft + 8) : v);
      pants.push([d * 91 * hip, y(845), -2, 80 * hip + extra, 88 * width + 12]);
      const rows = smoothRows(pants, detailed ? 2 : 1);
      if (d > 0) c.trousers = rows;
      const legPanel = loftClosed(c, rows, detailed ? 20 : 16, {
        shell: 1.3, warp(p, a) {
          p.x += d * (extra - 5.9) * Math.max(0, -d * Math.sin(a)) ** 4 * ease((p.y / y(1) - 575) / 105);
        }
      });
      clad(bottom, w.bottom + tag, legPanel, cargo ? finish(c, c.palette.primary, "denim") : cloth, legWeight);
      if (cargo) {
        clad(bottom, "UtilityPocket_" + tag, bevel(c, [d * (164 * hip + 22), y(737), 10], [28, 137, 121]), cloth, legWeight);
        clad(bottom, "StormFlap_" + tag, bevel(c, [d * (164 * hip + 34), y(792), 10], [13, 40, 127]), hide, legWeight);
      }
    }
    const x = d * 81 * hip, boot = w.footwear === "combat_boots", armor = w.footwear === "greaves";
    const sneaker = w.footwear === "sneakers", leather = armor ? buckle : sneaker ? lining : hide;
    const weight = p => blendBands(p.z, [[63, side + "Foot"], [146, side + "Toes"]]);
    const radius = (sneaker ? 46 : 43) * hip + 6;
    const stack = (name, rows, mat) => clad(shoes, name + "_" + tag, loftClosed(c,
      rows.map(([h, z, r, a]) => [x, y(h), z, radius * r, a]), detailed ? 20 : 12, { power: sneaker ? .79 : .87, shell: name === "Vamp" ? 3 : 0,
        warp(p) {
          p.x = x + (p.x - x) * (1 - .085 * Math.exp(-(((p.z - 4) / 36) ** 2)));
          p.y += y(6 * ease((p.z - 129) / 44));
        }
      }), mat, weight);
    stack("Outsole", [[0, 53, .94, 112], [6, 53, 1, 117], [22, 53, 1, 117], [26, 53, .97, 115]], sneaker ? lining : hide);
    stack("Vamp", [[24, 53, .97, 114], [52, 51, .99, 114], [73, 38, .97, 104],
      [91, 17, .93, 79], [109, -6, .9, 52]], leather);
    const rows = leg.filter(r => r[1] >= y(123) && r[1] < y(shaft)).map(([sx, h, z, a, b]) => [sx, h, z, a + 11, b + 12]);
    rows.unshift([x, y(95), -6, radius * .92, 52]);
    const lip = armor ? 60 : boot ? 53 : 41;
    rows.push([x, y(shaft), boot ? -14 : -6, lip * hip, (lip + 6) * width]);
    clad(shoes, "Shaft_" + tag, loftClosed(c, rows, detailed ? 20 : 12, { shell: 3 }), leather, legWeight);
    if (w.footwear === "loafers") {
      const band = [-1, -.7, 0, .7, 1].map(u => [x + 42 * hip * u, y(101 - u * u * 26), 73 + 4 * u, 12, 3]);
      clad(shoes, "PennyStrap_" + tag, loftRibbon(c, band, [0, 0, 1]), hide, weight);
      clad(shoes, "Bit_" + tag, bevel(c, [x, y(104), 74], [32, 6, 8]), buckle, weight);
    }
    if (detailed && (boot || sneaker)) {
      for (let i = 0; i < 5; i++) {
        const lace = [-1, -.5, 0, .5, 1].map(k => {
          const a = i + k * .28 * (-1) ** i;
          return [x + k * 31 * hip, y(77 + a * 7), 135 - 18.3 * a - k * k * (22 - i * 2), 2.8, 2.8];
        });
          clad(shoes, "Lace_" + tag + i, loftRibbon(c, lace, [0, 1, 0], 6, 1), sneaker ? trim : buckle, weight);
      }
    }
    if (sneaker) clad(shoes, "HeelStripe_" + tag, loftRibbon(c, [[x + d * radius * .88, y(40), -28, 9, 4],
      [x + d * radius * .98, y(69), 30, 10, 4], [x + d * radius * .84, y(103), 0, 9, 4]], [0, 1, 0]), trim, weight);
  }
}
function dressDetails(c) {
  const { w, hd, h, clad, lining, cloth, trim, hide, buckle, y } = c;
  if (w.headwear !== "none") {
    const head = part(c, "Headwear");
    const add = (name, g, mat) => clad(head, name, g, mat, "Head");
    const dome = (name, at, size, mat, tilt = 0) => add(name, oval(c, hd(...at), size.map(v => v * h), c.detailed ? 10 : 8, {
      warp(p) { p.y += tilt * (p.x - at[0] * h); }
    }), mat);
    if (w.headwear === "beret") {
      const felt = finish(c, c.palette.primary, "felt");
      const crown = [[218, 6, 72, 72], [224, 7, 87, 85], [235, 13, 100, 96],
        [247, 18, 99, 97], [258, 20, 86, 88], [268, 17, 59, 61], [271, 12, 16, 19]];
      const hat = (name, rows, mat) => add(name, loftClosed(c, rows.map(([a, x, w, r]) =>
        [...hd(x, a, -8), w * h, r * h]), c.detailed ? 28 : 16, {
        shell: 3 * h, warp(p, a, t) { p.y += (1.8 * Math.cos(5 * a) * t * h - p.x * .21); }
      }), mat);
      hat("Welt", [[220, 5, 77, 80], [229, 5, 84, 86]], hide);
      hat("Beret", crown, felt);
      dome("CrownButton", [12, 268, -8], [19, 5, 21], felt, -.21);
      dome("Cockade", [80, 220, 62], [11, 9, 9], buckle);
    } else if (w.headwear === "cap") {
      const cap = [[175, 101], [201, 96], [224, 84], [246, 56], [259, 22], [261, 6]];
      add("Cap", loftClosed(c, cap.map(([a, r]) => [...hd(0, a, -7), r * h, (r + 4) * h]),
        32, { shell: 3 * h }), cloth);
      dome("Peak", [0, 186, 109], [89, 8, 30], hide);
    } else if (w.headwear === "headphones") {
      const band = Array.from({ length: 13 }, (_, i) => {
        const a = i / 12 * Math.PI;
        return [...hd(113 * Math.cos(a), 86 + 177 * Math.sin(a), -4), 12 * h, 6 * h];
      });
      add("Band", loftRibbon(c, band, [0, 0, 1]), hide);
      for (const d of [-1, 1]) {
        dome("Cup" + d, [120 * d, 88, 0], [20, 43, 39], hide);
        dome("Inlay" + d, [138 * d, 88, 0], [7, 31, 29], trim);
      }
    } else if (w.headwear === "ribbon") {
      for (const d of [-1, 1]) {
        dome("Bow" + d, [54 * d, 177, -118], [54, 34, 16], trim, .3 * d);
        add("Streamer" + d, loftRibbon(c, [[26 * d, 173, -114, 13], [53 * d, 97, -139, 21],
          [68 * d, -25, -162, 22]].map(([x, a, z, r]) => [...hd(x, a, z), r * h, 4 * h])), trim);
      }
      dome("Knot", [0, 176, -126], [19, 21, 14], buckle);
    } else {
      for (const d of [-1, 1]) add("FeltEar" + d, loftClosed(c, [[67 * d, 231, 0, 18, 19],
        [70 * d, 249, 0, 23, 16], [84 * d, 285, -7, 3, 3]].map(([x, a, z, r, b]) => [...hd(x, a, z), r * h, b * h]), 12), hide);
    }
  }
  if (w.accessory === "none") return;
  const item = part(c, "Accessory"), aft = c.backSpace;
  if (w.accessory === "thigh_pouch") {
    const leg = smoothRows(c.sides[0].leg, c.detailed || c.real ? 2 : 1);
    const thigh = h => {
      const rows = c.trousers && y(h) >= c.trousers[0][1] ? c.trousers : leg;
      const i = rows.findIndex(row => row[1] >= y(h)), lo = rows[i - 1], hi = rows[i];
      return hi.map((v, j) => lo[j] + (v - lo[j]) * (y(h) - lo[1]) / (hi[1] - lo[1]));
    };
    for (const a of [670, 743]) {
      const band = [-7, 7].map(v => {
        const [x, h, z, rx, rz] = thigh(a + v);
        return [x, h, z, rx + 13, rz + 13];
      });
      clad(item, "Strap" + a, loftClosed(c, band, 24, { shell: .8, warp(p) { p.x = Math.max(-.4, p.x); } }), hide, "LeftUpperLeg");
    }
    const [x,,, radius] = thigh(767), mount = x + radius + 37;
    clad(item, "Pouch", bevel(c, [mount, y(705), 15], [52, 122, 91], .34), hide, "LeftUpperLeg");
    if (c.detailed) {
      clad(item, "PouchFlap", bevel(c, [mount, y(739), 49], [54, 48, 32], .48), hide, "LeftUpperLeg");
      clad(item, "PouchClasp", bevel(c, [mount, y(728), 66], [16, 14, 6]), buckle, "LeftUpperLeg");
    }
    clad(item, "Snap", bevel(c, [mount + 26, y(726), 15], [9, 17, 19]), buckle, "LeftUpperLeg");
  } else if (w.accessory === "choker_belt") {
    clad(item, "Choker", loftClosed(c, [1405, 1420].map(a => [0, y(a), -4, 55, 49]), 32, { shell: 2 }), hide, "Neck");
    clad(item, "Pendant", oval(c, [0, y(1411), 50], [10, 9, 5]), buckle, "Neck");
  } else if (w.accessory === "backpack") {
    clad(item, "Pack", bevel(c, [0, y(1204), -195 - aft], [267, 333, 139], .42), hide, "Chest");
    clad(item, "Pocket", bevel(c, [0, y(1150), -265 - aft], [225, 173, 51], .33), cloth, "Chest");
    clad(item, "Zip", bevel(c, [0, y(1210), -291 - aft], [188, 9, 7]), buckle, "Chest");
  } else {
    const path = [[-287, 799, -194], [0, 1108, -181], [287, 1441, -165]];
    clad(item, "CeremonialCase", loftRibbon(c, path.map(([x, a, z]) => [x, y(a), z - aft, 25, 19])), hide, "Chest");
    clad(item, "SilkWrap", loftRibbon(c, [[268, y(1419), -166 - aft, 27, 21], [372, y(1540), -163 - aft, 22, 17]]), lining, "Chest");
  }
}
