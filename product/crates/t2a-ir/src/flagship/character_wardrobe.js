function dressCharacter(c) {
  const { palette, physics, assembly } = c;
  c.cloth = finish(c, palette.primary, physics.cloth_preset === "denim" ? "denim" : "fabric");
  c.lining = finish(c, palette.secondary, "fabric");
  c.trim = finish(c, palette.accent, "paint");
  c.hide = finish(c, "#262533", "leather");
  c.buckle = finish(c, "#d8c7a6", "metal");
  c.clad = (group, name, geometry, material, weight, ink = .74) => put(c, group, name, geometry, material, weight, ink);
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
    if (!meta || !node.isMesh || node.userData.t2aOutline) return;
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
  return loftClosed(c, smoothRows(rows, c.detailed ? 3 : 2), c.detailed ? 80 : 48, {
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
  const base = armor ? finish(c, c.palette.primary, "metal") : crop || blazer ? lining : cloth;
  const rows = c.torso(crop ? 1160 : 1042, 1404, armor ? 15 : 9);
  clad(top, w.top, loftClosed(c, smoothRows(rows, detailed ? 3 : 2), detailed ? 48 : 24, {
    shell: 3, cut: (height, u) => height > y(1307) && height < y(armor ? 1404 : 1390) && Math.abs(Math.sin(2 * Math.PI * u)) > (armor ? .51 : .61)
  }), base, trunkWeight);
  const hem = rows[0];
  clad(top, "RibbedHem", loftClosed(c, [0, 1].map(i => [0, hem[1] + y(i * 21 - 2), hem[2], hem[3] + 7 + i * 4,
    hem[4] + 5 + i * 3]), 32, { shell: 3 }), hide, trunkWeight);
  const topLine = (name, points, mat, width = 4) => clad(top, name,
    loftRibbon(c, points.map(([x, h, z]) => [x, y(h), z, width, 2.4]), [1, 0, 0]), mat, trunkWeight, 0);
  const coat = w.outerwear !== "none" && c.garment("Outerwear", "loose", "UpperChest");
  const trench = w.outerwear === "trench_coat", cape = w.outerwear === "cape", vest = w.outerwear === "vest";
  if (coat) {
    const shell = c.torso(1108, 1307, 35);
    if (!vest) {
      const radius = Math.max(214 * c.hip, 166 * c.waist, 166 * c.chest) + 41;
      shell.unshift([0, y(trench ? 657 : cape ? 721 : 818), -13, radius + 30, 200],
        [0, y(952), -8, radius, 168], [0, y(1042), 0, radius * .89, 142]);
    }
    const gap = cape ? 1.24 : vest ? .17 : .65;
    if (cape || trench || vest) {
      const shoulderRows = [[0, y(1298), -7, 181 * c.chest, 134], [0, y(1376), -9, 145 * c.chest, 110],
        [0, y(1404), -4, 64, 62]];
      clad(coat, "Mantle", fabricPanel(c, shoulderRows, 2.31, 3.973, 5, 2), cape ? cloth : hide, trunkWeight);
    }
    const weight = p => {
      if (p.y >= y(1110)) return trunkWeight(p);
      const prefix = p.x > 0 ? "CoatTail_L_" : "CoatTail_R_";
      return blendBands(p.y / y(1), [[706, prefix + 3], [840, prefix + 2], [976, prefix + 1], [1055, prefix + 0], [1110, "Spine"]]);
    };
    clad(coat, w.outerwear, fabricPanel(c, shell, gap, 2 * Math.PI - gap, 6, 7), cape ? cloth : hide, weight, 1.12);
    for (const { d, tag } of c.sides) {
      const path = shell.map(([x, h, z, rx, rz]) => [x + d * rx * Math.sin(gap), h, z + rz * Math.cos(gap), 5, 5]);
      clad(coat, "Piping_" + tag, loftRibbon(c, path), cape ? trim : buckle, weight, .28);
    }
  }
  if (w.top === "hoodie") {
    clad(top, "Hood", oval(c, [0, y(1378), -146], [122, 77, 53]), cloth, "UpperChest");
  }
  if (jacket || armor || blazer) topLine("Fastening", rows.map(([, h, z,, rz]) => [0, h / y(1), z + rz + 1]), hide, 3);
  for (const { d, tag, arm, armWeight } of c.sides) {
    if (crop || blazer || armor) {
      const tape = rows.filter(r => r[1] >= y(1212)).map(([, h, z, rx, rz], i) => {
        const f = [.05, .34, .59, .67, .53, .45, .68][i];
        return [d * rx * f, h / y(1), z + Math.sqrt(1 - f * f) * rz + 2];
      });
      topLine("Lapels_" + tag, tape, blazer ? cloth : hide, blazer ? 13 : 6);
    }
    if (w.top === "hoodie") topLine("Drawcord_" + tag, [[29 * d, 1393, 54], [32 * d, 1345, 80],
      [38 * d, 1282, 124]], lining, 2.4);
    if (detailed && (crop || jacket)) {
      const fastening = [[0, y(1203), 107, 8, 4], [d * 59 * c.chest, y(1204), 99, 8, 4],
        [d * 112 * c.chest, y(1214), 73, 8, 4]];
      clad(top, "Harness_" + tag, loftRibbon(c, fastening, [0, 1, 0]), hide, trunkWeight, .32);
      clad(top, "Clasp_" + tag, bevel(c, [d * 34 * c.chest, y(1204), 107], [13, 22, 7]), buckle, trunkWeight);
    }
    const puff = coat && !cape && !vest;
    if (puff || !crop) {
      const sleeve = arm.slice(puff && !trench ? 2 : 1).map(([x, h, z, a, b], i) => {
        const extra = puff ? 21 + 8 * Math.sin(i * 4.1) : armor ? 15 : 12;
        return [x, h, z, a + extra, b + extra];
      });
      const parent = puff ? coat : top;
      if (puff && !trench) {
        const drape = [[shoulder + 64, 1338, -54, 13, 17], [shoulder + 39, 1310, -65, 24, 34],
          [shoulder + 5, 1285, -77, 27, 44], [shoulder - 44, 1256, -102, 27, 43]];
        clad(coat, "DroppedShoulder_" + tag, loftRibbon(c, drape.map(([x, a, z, r, b]) =>
          [d * x, y(a), z, r, b]), [0, 0, 1], 16), hide, armWeight);
      }
      const sleeveRows = smoothRows(sleeve, detailed ? 5 : 2);
      const shell = loftClosed(c, sleeveRows, detailed ? 24 : 12, {
        across: [0, 1, 0], shell: 3,
        warp(p, a, t, row) {
          if (!puff) return;
          const folds = Math.sin(56 * t + 3 * Math.sin(a + t * 10)) + .45 * Math.sin(92 * t + 2 * a);
          const relief = 1 + .067 * Math.sin(t * Math.PI) * folds;
          p.y = row[1] + (p.y - row[1]) * relief;
          p.z = row[2] + (p.z - row[2]) * relief;
        }
      });
      clad(parent, "Sleeve_" + tag, shell, puff ? hide : armor ? base : cloth, armWeight);
      if (detailed && puff) {
        const loop = [[255, 59], [262, 60], [280, 60], [285, 59]].map(([dx, a]) =>
          [d * (shoulder + dx), y(1364), -9, a * c.width, a * c.width]);
        clad(parent, "ArmBand_" + tag, loftClosed(c, loop, 24, { shell: 4, across: [0, 1, 0] }), cloth, armWeight);
        clad(parent, "ArmSnap_" + tag, bevel(c, [d * (shoulder + 268), y(1364), 54 * c.width], [22, 35, 8]), buckle, armWeight);
      }
      const last = sleeve[sleeve.length - 1];
      const cuff = [0, 1].map(i => [d * (shoulder + 491 + 27 * i), last[1], 0, last[3] + 6, last[4] + 6]);
      clad(parent, "Cuff_" + tag, loftRibbon(c, cuff, [0, 1, 0], 16, 2, 3), puff ? hide : lining, armWeight);
      if (detailed) clad(parent, "CuffStud_" + tag, oval(c, [cuff[0][0] + d * 10, last[1], last[4] + 5], [5, 6, 4], 10), buckle, armWeight);
    }
  }
}

function dressLower(c) {
  const { w, hip, width, waist, y, detailed, clad, cloth, lining, trim, hide, buckle } = c;
  const skirt = w.bottom.endsWith("skirt"), asym = w.bottom.startsWith("asymmetric"), shorts = w.bottom === "shorts";
  const bottom = c.garment("Bottom", skirt ? "loose" : "tailored", "Hips");
  const shoes = part(c, "Footwear");
  const belt = Math.max(141 * waist, 150 * hip) + 12, hem = Math.max(202 * hip, belt + 14);
  if (skirt) {
    const rows = [[796, hem, 151], [816, hem - 3, 146], [905, hem - 12, 139], [965, 182 * hip, 127],
      [1018, belt + 5, 116], [1045, belt, 106]].map(([h, r, z]) => [0, y(h), 0, r, z]);
    const skirtWeight = p => {
      const tag = Math.abs(p.x) > Math.abs(p.z) * 1.42 ? p.x > 0 ? "L" : "R" : p.z > 0 ? "F" : "B";
      const key = "Skirt_" + tag + "_";
      return blendBands(p.y / y(1), [[806, key + 2], [928, key + 1], [992, key + 0], [1045, "Hips"]]);
    };
    const g = loftClosed(c, smoothRows(rows, detailed ? 4 : 2), detailed ? 120 : 80, {
      shell: 3,
      warp(p, a, t) {
        const fold = (1 - t) * (7 * Math.sin(20 * a) + 3 * Math.cos(40 * a));
        p.x += Math.sin(a) * fold;
        p.z += Math.cos(a) * fold;
        if (asym) p.y += y((1 - t) * (18 * Math.sin(a + .4) + 6 * Math.cos(3 * a)));
      }
    });
    clad(bottom, w.bottom, g, cloth, skirtWeight, 1);
    if (asym) {
      const panel = rows.map(([x, h, z, rx, rz], i) => [x, h + y(32 - i * 7), z, rx + 18, rz + 18]);
      clad(bottom, "Overwrap", fabricPanel(c, panel, -1.13, .49, 3, 3), lining, skirtWeight);
      if (detailed) {
        const tabs = [[-.87, -.59], [-.42, -.16]];
        for (const [a, b] of tabs) {
          const facing = panel.slice(0, 4).map(([x, h, z, w, r], j) => [x, h + y(31 - j * 7), z, w + 8, r + 8]);
          clad(bottom, "Welt_" + a, fabricPanel(c, facing, a, b, 2, 1), lining, skirtWeight, .39);
          for (const h of [874, 887]) {
            const arc = [a, (a + b) / 2, b].map(u => [(hem + 24) * Math.sin(u), y(h), 172 * Math.cos(u), 2.3, 2.2]);
            clad(bottom, "Signal_" + h + a, loftRibbon(c, arc, [0, 1, 0]), trim, skirtWeight, 0);
          }
        }
        const beltPath = [[0, 1034, 133], [74, 1021, 126], [134, 1005, 91], [178, 988, 35]];
        clad(bottom, "BeltCord", loftRibbon(c, beltPath.map(([x, h, z]) =>
          [x * hip, y(h), z, 5, 4]), [0, 1, 0]), trim, skirtWeight);
      }
      clad(bottom, "Sash", loftRibbon(c, [[-belt, y(1024), 18, 15, 4], [-hem - 12, y(878), 12, 25, 5],
        [-hem - 39, y(686), 27, 17, 4], [-hem - 50, y(611), 14, 5, 2]]), cloth, skirtWeight);
    }
  } else {
    clad(bottom, "Yoke", loftClosed(c, [[0, y(851), -2, 193 * hip, 131], [0, y(948), -9, 187 * hip, 127],
      [0, y(1045), 0, belt, 105]], 32, { shell: 3 }), cloth, "Hips");
  }
  clad(bottom, "Belt", loftClosed(c, [[0, y(1012), 0, belt + 14, 125], [0, y(1052), 0, belt + 10, 120]], 40, { shell: 3 }), hide, "Hips");
  clad(bottom, "Buckle", bevel(c, [0, y(1033), 123], [56, 36, 12]), buckle, "Hips");
  clad(bottom, "Enamel", bevel(c, [0, y(1033), 129], [38, 23, 6]), trim, "Hips");
  for (const { side, d, tag, leg, legWeight } of c.sides) {
    if (!skirt) {
      const cargo = w.bottom === "cargo_pants";
      const pants = leg.slice(shorts ? 9 : 1, -2).map(([x, h, z, a, b]) => [x, h, z, a + (cargo ? 18 : 10), b + (cargo ? 21 : 12)]);
      pants.push([d * 89 * hip, y(874), 0, 91 * hip, 101 * width]);
      const legPanel = loftClosed(c, smoothRows(pants, 3), detailed ? 32 : 16, {
        shell: 3, warp(p) { p.x = d * Math.max(1, d * p.x); }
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
    const radius = 48 * hip + 7;
    const stack = (name, rows, mat) => clad(shoes, name + "_" + tag, loftClosed(c,
      rows.map(([h, z, r, a]) => [x, y(h), z, radius * r, a]), detailed ? 32 : 16, { power: .67, shell: name === "Vamp" ? 3 : 0 }), mat, weight);
    stack("Outsole", [[0, 55, .94, 123], [7, 55, 1, 129], [25, 55, 1, 129], [31, 55, .97, 126]], sneaker ? lining : hide);
    stack("Vamp", [[25, 55, .96, 124], [58, 53, .98, 122], [79, 42, .93, 108],
      [98, 23, .94, 91], [114, -5, .9, 61]], leather);
    const shaft = armor ? 480 : boot ? 277 : sneaker ? 153 : 127;
    const rows = leg.filter(r => r[1] >= y(123) && r[1] < y(shaft)).map(([sx, h, z, a, b]) => [sx, h, z, a + 17, b + 17]);
    rows.unshift([x, y(102), -8, radius * .94, 65]);
    rows.push([x, y(shaft), -10, radius + (boot || armor ? 13 : 0), boot || armor ? 76 : 53]);
    clad(shoes, "Shaft_" + tag, loftClosed(c, rows, 24, { shell: 3 }), leather, legWeight);
    if (detailed && (boot || sneaker)) {
      for (let i = 0; i < 5; i++) {
        const lace = [-1, 0, 1].map(k => [x + k * 29 * hip, y(89 + i * 6 - 4 * Math.abs(k)),
          139 - 17 * i + k * 5 * (-1) ** i, 2.8, 2.8]);
        clad(shoes, "Lace_" + tag + i, loftRibbon(c, lace, [0, 1, 0]), sneaker ? trim : buckle, weight, 0);
      }
    }
    if (sneaker) clad(shoes, "HeelStripe_" + tag, loftRibbon(c, [[x + d * radius * .88, y(40), -28, 9, 4],
      [x + d * radius * .98, y(69), 30, 10, 4], [x + d * radius * .84, y(103), 0, 9, 4]], [0, 1, 0]), trim, weight);
  }
}

function dressDetails(c) {
  const { w, hd, h, clad, lining, cloth, trim, hide, buckle, y, hip } = c;
  if (w.headwear !== "none") {
    const head = part(c, "Headwear");
    const add = (name, g, mat) => clad(head, name, g, mat, "Head");
    const dome = (name, at, size, mat, tilt = 0) => add(name, oval(c, hd(...at), size.map(v => v * h), 24, {
      warp(p) { p.y += tilt * (p.x - at[0] * h); }
    }), mat);
    if (w.headwear === "beret") {
      dome("Welt", [57, 234, -6], [76, 9, 86], hide, -.47);
      dome("Beret", [59, 245, -8], [82, 21, 92], cloth, -.43);
      dome("Cockade", [109, 233, 48], [11, 9, 9], buckle);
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
  const item = part(c, "Accessory");
  if (w.accessory === "thigh_pouch") {
    const x = 88 * hip, radius = 68 * hip + (w.bottom === "cargo_pants" ? 22 : 5);
    for (const a of [670, 743]) clad(item, "Strap" + a, loftClosed(c, [-9, 9].map(v =>
      [x, y(a + v), 8, radius + 5, 89 * c.width]), 24, { shell: 2 }), hide, "LeftUpperLeg");
    clad(item, "Pouch", bevel(c, [x + radius + 30, y(705), 15], [52, 122, 91], .34), hide, "LeftUpperLeg");
    if (c.detailed) {
      clad(item, "PouchFlap", bevel(c, [x + radius + 30, y(739), 49], [54, 48, 32], .48), hide, "LeftUpperLeg");
      clad(item, "PouchClasp", bevel(c, [x + radius + 30, y(728), 66], [16, 14, 6]), buckle, "LeftUpperLeg");
    }
    clad(item, "Snap", bevel(c, [x + radius + 56, y(726), 15], [9, 17, 19]), buckle, "LeftUpperLeg");
  } else if (w.accessory === "choker_belt") {
    clad(item, "Choker", loftClosed(c, [1405, 1420].map(a => [0, y(a), -4, 55, 49]), 32, { shell: 2 }), hide, "Neck");
    clad(item, "Pendant", oval(c, [0, y(1411), 50], [10, 9, 5]), buckle, "Neck");
  } else if (w.accessory === "backpack") {
    clad(item, "Pack", bevel(c, [0, y(1204), -195], [267, 333, 139], .42), hide, "Chest");
    clad(item, "Pocket", bevel(c, [0, y(1150), -265], [225, 173, 51], .33), cloth, "Chest");
    clad(item, "Zip", bevel(c, [0, y(1210), -291], [188, 9, 7]), buckle, "Chest");
  } else {
    const path = [[-287, 799, -194], [0, 1108, -181], [287, 1441, -165]];
    clad(item, "CeremonialCase", loftRibbon(c, path.map(([x, a, z]) => [x, y(a), z, 25, 19])), hide, "Chest");
    clad(item, "SilkWrap", loftRibbon(c, [[268, y(1419), -166, 27, 21], [372, y(1540), -163, 22, 17]]), lining, "Chest");
  }
}
