function buildFlagshipCategory(c) {
  const s = c.spec, p = s.proportions || {}, real = s.art_style === "realistic";
  c.unit = (s.height ?? (real ? 1.75 : 1.68)) / 1680;
  c.head = 1680 / (s.head_ratio ?? (real ? 7.5 : 6.55));
  c.chin = 1680 - c.head;
  c.real = real;
  c.h = c.head / 257;
  c.y = y => y * c.chin / 1423;
  c.hd = (x, y, z) => [x * c.h, c.chin + y * c.h, z * c.h];
  c.width = ({ slim: .91, athletic: 1.055, regular: 1, broad: 1.14 })[s.build] || 1;
  c.hip = c.width * (p.hip ?? 1);
  c.shoulder = 162 * c.width * (p.shoulder ?? 1);
  c.waist = c.width * (p.waist ?? 1);
  c.chest = c.width * (p.chest ?? 1);
  c.w = { hair_style: "layered_bob", headwear: "beret", top: "tactical_crop", outerwear: "off_shoulder_jacket",
    bottom: "asymmetric_pleated_skirt", footwear: "sneakers", accessory: "thigh_pouch", ...s.wardrobe };
  c.physics = { hair_stiffness: .46, hair_drag: .24, jiggle_elasticity: .16, cloth_preset: "pleated", wind: [.2, 0, -.15], ...s.physics };
  c.sides = [1, -1].map(d => ({ d, side: d > 0 ? "Left" : "Right", tag: d > 0 ? "L" : "R" }));
  c.eyeY = real ? 111 : 86;
  c.eyeX = real ? 36.5 : 34.2;
  c.skinMat = finish(c, c.palette.skin, "skin");
  c.body = part(c, "Body");
  rigCharacter(c);
  sculptBody(c);
  sculptFace(c);
  buildHair(c);
  dressCharacter(c);
}

function blendBands(value, bands) {
  if (value <= bands[0][0]) return [[bands[0][1], 1]];
  for (let i = 1; i < bands.length; i++) {
    const [high, next] = bands[i], [low, prev] = bands[i - 1];
    if (value <= high) {
      const t = ease((value - low) / (high - low));
      return prev === next ? [[prev, 1]] : [[prev, 1 - t], [next, t]];
    }
  }
  return [[bands[bands.length - 1][1], 1]];
}

function rigCharacter(c) {
  const { T, unit, y, hd, physics, assembly, shoulder } = c;
  const indices = new Map(), origins = new Map(), bones = c.bones = [];
  const springs = [], colliders = [], zones = [], humanBones = {};
  function bone(name, parent, at, humanoid = true) {
    const node = new T.Bone();
    node.name = name;
    origins.set(name, new T.Vector3(...at).multiplyScalar(unit));
    node.position.copy(origins.get(name));
    if (parent) node.position.sub(origins.get(parent));
    (parent ? bones[indices.get(parent)] : assembly).add(node);
    indices.set(name, bones.length);
    bones.push(node);
    if (humanoid) humanBones[name[0].toLowerCase() + name.slice(1)] = { node: name };
    return name;
  }
  function chain(prefix, parent, start, delta, n, type) {
    const joints = [];
    for (let i = 0; i < n; i++) {
      parent = bone(prefix + "_" + i, parent, start.map((v, k) => v + delta[k] * i), false);
      joints.push({ node: parent, stiffness: physics.hair_stiffness, dragForce: physics.hair_drag,
        hitRadius: 10 * unit, gravityPower: .28, gravityDir: [0, -1, 0] });
    }
    springs.push({ name: prefix, type, joints, colliderGroups: [0] });
  }
  function capsule(node, tail, radius) {
    colliders.push({ node, shape: { capsule: { offset: [0, 0, 0],
      tail: origins.get(tail).clone().sub(origins.get(node)).toArray(), radius: radius * unit } } });
  }
  bone("Hips", null, [0, y(955), -5]);
  bone("Spine", "Hips", [0, y(1080), 5]);
  bone("Chest", "Spine", [0, y(1200), -8]);
  bone("UpperChest", "Chest", [0, y(1320), -12]);
  bone("Neck", "UpperChest", [0, y(1388), -8]);
  bone("Head", "Neck", hd(0, 39, 0));
  bone("Jaw", "Head", hd(0, 58, 27));
  capsule("Spine", "UpperChest", 91 * c.chest);
  capsule("Neck", "Head", 42);
  chain("Hair_Bangs", "Head", hd(0, 205, 66), [0, -48 * c.h, 13 * c.h], 3, "hair");
  chain("Hair_Back", "Head", hd(0, 192, -84), [0, -76 * c.h, -11 * c.h], 4, "hair");
  for (const { d, side, tag } of c.sides) {
    bone(side + "Eye", "Head", hd(d * c.eyeX, c.eyeY, 60));
    bone(side + "Shoulder", "UpperChest", [d * 50, y(1380), -7]);
    bone(side + "UpperArm", side + "Shoulder", [d * shoulder, y(1365), 0]);
    bone(side + "LowerArm", side + "UpperArm", [d * (shoulder + 265), y(1365), -11]);
    bone(side + "Hand", side + "LowerArm", [d * (shoulder + 513), y(1364), 0]);
    bone(side + "UpperLeg", "Hips", [d * 91 * c.hip, y(930), -3]);
    bone(side + "LowerLeg", side + "UpperLeg", [d * 83 * c.hip, y(567), 14]);
    bone(side + "Foot", side + "LowerLeg", [d * 81 * c.hip, y(123), -8]);
    bone(side + "Toes", side + "Foot", [d * 81 * c.hip, y(45), 112]);
    for (const [i, finger] of ["Thumb", "Index", "Middle", "Ring", "Little"].entries()) {
      let parent = side + "Hand";
      const segments = i ? ["Proximal", "Intermediate", "Distal"] : ["Metacarpal", "Proximal", "Distal"];
      segments.forEach((suffix, j) => {
        parent = bone(side + finger + suffix, parent, fingerAt(c, d, i, j));
      });
    }
    for (const [name, parent, x, height, z] of [["Bust", "Chest", 62, 1250, 73],
      ["Glute", "Hips", 69, 934, -64], ["ThighSoft", side + "UpperLeg", 92, 802, 48]]) {
      const node = bone(name + "_" + tag, parent, [x * d, y(height), z], false);
      zones.push({ node, elasticity: physics.jiggle_elasticity, damping: .64, maxOffset: unit * 7 });
    }
    capsule(side + "UpperLeg", side + "LowerLeg", 72 * c.hip);
    capsule(side + "LowerLeg", side + "Foot", 47);
    capsule(side + "UpperArm", side + "LowerArm", 43 * c.width);
    chain("Hair_Side_" + tag, "Head", hd(d * 83, 150, 39), [d * 5, -62 * c.h, 2], 3, "hair");
    chain("Hair_Tail_" + tag, "Head", hd(d * 84, 186, -68), [d * 14, -112, -38], 5, "hair");
    chain("CoatTail_" + tag, "Chest", [d * 119, y(1110), -77], [d * 12, -106, -22], 4, "cloth");
  }
  for (const [tag, x, z] of [["F", 0, 92], ["B", 0, -92], ["L", 134, 0], ["R", -134, 0]]) {
    chain("Skirt_" + tag, "Hips", [x, y(1042), z], [x * .15, -88, z * .14], 3, "cloth");
  }
  assembly.userData.vrmHumanoid = { humanBones };
  assembly.userData.t2aPhysics = { wind: physics.wind, springBones: { specVersion: "1.0", springs, colliders,
    colliderGroups: [{ name: "Body", colliders: colliders.map((_, i) => i) }] }, jiggleZones: zones,
    cloth: { preset: physics.cloth_preset, garments: [], weldSeams: true, penetrationTruncation: true } };
  c.skin = (g, weights) => {
    const pos = g.attributes.position, ids = new Uint16Array(pos.count * 4), values = new Float32Array(ids.length);
    const point = new T.Vector3();
    for (let i = 0; i < pos.count; i++) {
      point.fromBufferAttribute(pos, i).divideScalar(unit);
      const pairs = typeof weights === "string" ? [[weights, 1]] : weights(point, i, g);
      let balance = 65536;
      for (let j = 0; j < pairs.length; j++) {
        const [key, w] = pairs[j];
        if (!indices.has(key) || j >= 4) throw new Error("Invalid skin influence " + key);
        const ticks = j === pairs.length - 1 ? balance : Math.min(balance, Math.round(65536 * saturate(w)));
        ids[4 * i + j] = indices.get(key);
        values[4 * i + j] = ticks / 65536;
        balance -= ticks;
      }
    }
    g.setAttribute("skinIndex", new T.Uint16BufferAttribute(ids, 4));
    g.setAttribute("skinWeight", new T.Float32BufferAttribute(values, 4));
  };
}

function fingerAt(c, d, i, j) {
  const length = [63, 77, 85, 79, 64][i], t = [0, .43, .75, 1][j];
  const start = [534, 587, 590, 586, 578][i], fan = 2.5 - i;
  const bend = i ? 3 - 1.9 * fan * fan - (11 + 2 * i) * t * t : -6 - 21 * t + 4 * t * t;
  return [d * (c.shoulder + start + length * t), c.y(1362) + bend,
    i ? fan * (17.6 + 7.4 * t) : 13 + 62 * t - 13 * t * t];
}

function sculptBody(c) {
  const { y, width, hip, waist, chest, shoulder, body, skinMat, detailed } = c;
  const skin = (name, g, weights) => put(c, body, name, g, skinMat, weights);
  const count = detailed ? 24 : 16;
  function shoulderBlend(g) {
    const { normal, position } = g.attributes;
    const n = new c.T.Vector3(), radial = n.clone(), p = n.clone();
    for (let i = 0; i < position.count; i++) {
      p.fromBufferAttribute(position, i).divideScalar(c.unit);
      const x = Math.abs(p.x) / shoulder, h = p.y / y(1);
      const blend = ease((x - .38) / .34) * (1 - ease((x - .95) / .42)) * ease((h - 1298) / 47);
      if (!blend) continue;
      radial.set(Math.sign(p.x) * 18 * (1 - x), h - 1357, 1.12 * (p.z + 4)).normalize();
      n.fromBufferAttribute(normal, i).lerp(radial, blend * .93).normalize();
      normal.setXYZ(i, n.x, n.y, n.z);
    }
    return g;
  }
  c.armhole = .84 * shoulder + 13 * chest;
  const rib = .78 * 148 * chest + .22 * .91 * shoulder;
  c.trunk = [[878, 96 * hip, 68, -7], [917, 157 * hip, 98, -12], [956, 163 * hip, 102, -10],
    [1000, 148 * hip, 92, -2], [1042, 130 * waist, 86, 2], [1108, 111 * waist, 75, 7],
    [1160, 123 * chest, 81, 4], [1212, 133 * chest, 91, 4], [1262, .65 * rib + .35 * c.armhole, 105, 9],
    [1307, .26 * rib + .74 * c.armhole, 89, -3], [1350, c.armhole, 76, -8],
    [1376, shoulder * .925, 64, -7], [1390, shoulder * .69, 53, -7], [1404, 49, 41, -5],
    [1426, 37, 37, -3], [1477, 43, 44, 1]];
  c.torso = (low, high, margin = 0) => c.trunk.filter(r => r[0] >= low && r[0] <= high)
    .map(([h, w, depth, z]) => [0, y(h), z, w + margin, depth + margin]);
  c.trunkWeight = p => {
    const h = p.y / y(1), side = p.x > 0 ? "L" : "R";
    const pairs = blendBands(h, [[955, "Hips"], [1095, "Spine"], [1225, "Chest"], [1354, "UpperChest"], [1420, "Neck"], [1470, "Head"]]);
    const front = h > 1120, soft = .27 * Math.exp(-(((h - (front ? 1257 : 939)) / 51) ** 2)) * saturate((front ? p.z : -p.z) / 88);
    return [...pairs.map(([name, w]) => [name, w * (1 - soft)]), [(front ? "Bust_" : "Glute_") + side, soft]];
  };
  skin("Torso", shoulderBlend(loftClosed(c, smoothRows(c.torso(0, 1500), detailed ? 2 : 1), count, {
    warp(p, a) {
      const u = Math.abs(p.x) / shoulder, ridge = (p.y / y(1) - 1360 - 21 * u) / 9;
      p.z += 2.8 * Math.exp(-ridge * ridge) * Math.max(0, Math.cos(a)) * ease(7 * u);
    }
  })), c.trunkWeight);
  for (const arm of c.sides) {
    const { d, side, tag } = arm;
    const limb = name => side + name;
    arm.armWeight = p => blendBands(Math.abs(p.x) - shoulder, [[-48, limb("Shoulder")], [35, limb("UpperArm")],
      [226, limb("UpperArm")], [305, limb("LowerArm")], [488, limb("LowerArm")], [535, limb("Hand")]]);
    arm.legWeight = p => {
      const h = p.y / y(1);
      const pairs = blendBands(h, [[65, limb("Foot")], [155, limb("LowerLeg")], [507, limb("LowerLeg")],
        [625, limb("UpperLeg")], [880, limb("UpperLeg")], [977, "Hips"]]);
      const soft = .19 * Math.exp(-(((h - 780) / 98) ** 2));
      return [...pairs.map(([name, w]) => [name, w * (1 - soft)]), ["ThighSoft_" + tag, soft]];
    };
    arm.leg = [[83, 81, 29, 31, -9], [123, 81, 27, 30, -8], [184, 82, 29, 33, -9],
      [309, 87, 44, 50, -17], [394, 88, 51, 56, -16], [481, 84, 43, 46, 2],
      [528, 82, 39, 41, 10], [567, 83, 43, 48, 15], [603, 83, 45, 49, 13],
      [682, 85, 56, 62, 8], [790, 91, 73, 79, 1], [876, 90, 81, 89, -3], [941, 84, 75, 83, -5]]
      .map(([h, x, r, depth, z]) => [d * x * hip, y(h), z, r * hip, depth * width]);
    skin(side + "Leg", loftClosed(c, smoothRows(arm.leg, detailed || c.real ? 2 : 1), count), arm.legWeight);
    arm.arm = [[-.41 * shoulder, 1350, -5, 32], [0, 1362, -2, 48], [48, 1365, -1, 48], [130, 1366, -4, 43],
      [222, 1366, -8, 34], [259, 1365, -10, 32], [275, 1364, -10, 33], [309, 1365, -8, 37],
      [353, 1365, -5, 39], [465, 1364, -1, 27], [516, 1364, 0, 22]]
      .map(([x, h, z, r]) => [d * (shoulder + x), y(h), z, Math.min(53, r * width), r * width * .92]);
    skin(side + "Arm", shoulderBlend(loftRibbon(c, arm.arm, [0, 1, 0], detailed ? 16 : 10)), arm.armWeight);
    const palm = [[505, 20, 21], [534, 18, 30], [559, 16, 37], [579, 14, 38], [593, 11, 33], [600, 6, 22]]
      .map(([x, w, r]) => [d * (shoulder + x), y(1364), 0, w, r]);
    skin(side + "Palm", loftClosed(c, smoothRows(palm, detailed ? 2 : 1), detailed ? 12 : 8, {
      across: [0, 1, 0], warp(p, a, t) {
        const arch = p.z / 36, thenar = Math.exp(-(((t - .42) / .25) ** 2 + ((arch - .45) / .45) ** 2));
        p.y -= ease(t * 2) * (7 * arch * arch + 1.6 * arch) + thenar * 5 * Math.max(0, -Math.sin(a));
        p.x -= d * ease((t - .54) * 2.2) * (8 * arch * arch - 4 * arch);
      }
    }), limb("Hand"));
    for (const [i, name] of ["Thumb", "Index", "Middle", "Ring", "Little"].entries()) {
      const radius = [1.23, 1, 1.05, .97, .85][i];
      const path = [0, 1, 2, 3].map(j => [...fingerAt(c, d, i, j), [9.6, 8, 6.8, 5.6][j] * radius, [9, 7.5, 6.4, 5][j] * radius]);
      const [x, h, z] = path[3];
      path.push([x + d * 4, h - 1.8, z + (i ? 0 : 1.4), 2.8 * radius, 2.5 * radius]);
      const joints = i ? ["Proximal", "Intermediate", "Distal"] : ["Metacarpal", "Proximal", "Distal"];
      const bands = [[Math.abs(path[0][0]) - 8, limb("Hand")], ...joints.map((j, k) => [Math.abs(path[k][0]) + 7, side + name + j])];
      skin(side + name + "Digit", loftRibbon(c, path, [0, 1, 0], detailed ? 8 : 6), p => blendBands(Math.abs(p.x), bands));
    }
    const foot = (offset, h, z, w, r) => [d * (81 + offset) * hip, y(h), z, w * hip, y(r)];
    const sole = [foot(0, 62, -42, 12, 14), foot(0, 63, -27, 24, 26), foot(0, 63, -6, 29, 29),
      foot(2, 60, 33, 26, 22), foot(2, 53, 74, 33, 19), foot(0, 49, 98, 34, 15), foot(-3, 47, 112, 27, 11)];
    skin(side + "Instep", loftRibbon(c, sole, [1, 0, 0], detailed ? 12 : 8),
      p => blendBands(p.z, [[70, limb("Foot")], [126, limb("Toes")]]));
    if (c.real) for (const [i, x] of [-20, -6, 6, 17, 26].entries()) {
      const tip = [142, 140, 135, 128, 121][i], r = [8.2, 6.5, 6, 5.4, 4.8][i];
      const toe = [foot(x, 48, 97, r, r + 2), foot(x * .94, 46, tip - 8, r, r + 1), foot(x * .88, 47, tip, .54 * r, .65 * r)];
      skin(side + "Toe" + i, loftRibbon(c, toe, [1, 0, 0], detailed ? 8 : 6), limb("Toes"));
    }
  }
}

function sculptFace(c) {
  const { T, hd, h, real, body, skinMat, detailed, palette, eyeX, eyeY } = c;
  const features = part(c, "Face");
  const ink = finish(c, palette.outline), lips = finish(c, real ? "#aa5352" : "#c76f6d");
  const sizes = (a, b, d) => [a * h, b * h, d * h];
  const lower = real ? [[0, 51, 9, 11], [7, 36, 33, 34], [22, 19, 54, 54], [38, 9, 65, 66],
    [52, 5, 71, 72], [59, 1, 74, 77], [70, -2, 78, 82], [94, -5, 82, 88]] :
    [[0, 61, 4, 6], [4, 56, 12, 14], [13, 43, 28, 28], [25, 23, 48, 50],
      [39, 11, 60, 65], [58, 2, 72, 77], [76, -3, 79, 84], [100, -6, 83, 89]];
  const rows = [...lower, [129, -7, 87, 92], [160, -8, 89, 91], [186, -9, 85, 85], [206, -12, 70, 69],
    [218, -13, 51, 51], [229, -13, 25, 26], [232, -13, 9, 9]]
    .map(([y, z, rx, rz]) => [...hd(0, y, z), rx * h, rz * h]);
  const noseY = real ? 65 : 52;
  function sculpt(p, angle, t, row) {
    if (real) {
      angle -= .62 * Math.sin(angle);
      p.x = row[3] * Math.sin(angle);
      p.z = row[2] + row[4] * Math.cos(angle);
    }
    const x = p.x / h, y = (p.y - c.chin) / h;
    const gauss = (u, v) => Math.exp(-u * u - v * v);
    const tip = gauss(x / (real ? 12 : 8), (y - noseY) / 8);
    const bridge = gauss(x / 10, (y - noseY - 14) / (real ? 30 : 20));
    const socket = gauss((Math.abs(x) - eyeX) / (real ? 20 : 24), (y - eyeY) / (real ? 13 : 18));
    const wings = gauss((Math.abs(x) - 11) / 5.4, (y - 62) / 5.3);
    const nostril = gauss((Math.abs(x) - 8) / 3.4, (y - 59) / 2.5);
    const brow = gauss((Math.abs(x) - eyeX) / 24, (y - eyeY - 17) / 9);
    const cheeks = gauss((Math.abs(x) - 46) / 25, (y - eyeY + 22) / 17);
    p.z += h * Math.max(0, Math.cos(angle)) * ((real ? 11 : 6) * tip + (real ? 10 : 5.5) * bridge
      - (real ? 5.5 : 3.8) * socket + 4 * cheeks + (real ? 10.7 * wings - 9 * nostril + 2.6 * brow : 0));
  }
  const face = loftClosed(c, smoothRows(rows, detailed ? 3 : 2), detailed ? (real ? 56 : 36) : (real ? 48 : 32), { warp: sculpt });
  if (c.anime) applyAnimeFaceNormals(c, face, new T.Vector3(...hd(0, 102, -25)), new T.Vector3(...sizes(105, 138, 97)));
  const jaw = p => blendBands(p.y, [[c.chin - 36 * h, "Jaw"], [c.chin + 51 * h, "Head"]]);
  const blush = [], point = new T.Vector3();
  for (let i = 0; i < face.attributes.position.count; i++) {
    point.fromBufferAttribute(face.attributes.position, i).divideScalar(c.unit);
    const u = (Math.abs(point.x / h) - 46) / 21, v = ((point.y - c.chin) / h - eyeY + 24) / 14;
    const tint = (real ? .12 : .28) * Math.exp(-u * u - v * v) * saturate(point.z / (48 * h));
    blush.push(1 + .16 * tint, 1 - tint, 1 - .75 * tint);
  }
  face.setAttribute("color", new T.Float32BufferAttribute(blush, 3));
  put(c, body, "FaceSculpt", face, skinMat, jaw);
  const ray = new T.Ray(new T.Vector3(), new T.Vector3(0, 0, -1)), hit = new T.Vector3();
  const patches = [];
  for (let i = 0; i < face.index.count; i += 3) {
    const tri = new T.Triangle().setFromAttributeAndIndices(face.attributes.position,
      face.index.getX(i), face.index.getX(i + 1), face.index.getX(i + 2));
    if (tri.getNormal(point).z > 0) patches.push([tri, Math.min(tri.a.y, tri.b.y, tri.c.y), Math.max(tri.a.y, tri.b.y, tri.c.y)]);
  }
  function conform(g) {
    const p = g.attributes.position;
    for (let i = 0; i < p.count; i++) {
      ray.origin.set(p.getX(i), p.getY(i), 1);
      for (const [tri, low, high] of patches) {
        if (p.getY(i) < low || p.getY(i) > high) continue;
        if (ray.intersectTriangle(tri.a, tri.b, tri.c, true, hit)) {
          p.setZ(i, p.getZ(i) + hit.z);
          break;
        }
      }
    }
    g.computeVertexNormals();
    return g;
  }
  function line(name, path, material, weight = "Head") {
    const rows = path.map(([x, y, z, radius, depth]) => [...hd(x, y, z), h * radius, h * (depth ?? radius)]);
    const g = loftRibbon(c, rows, [0, 1, 0], detailed ? 6 : 4);
    put(c, features, name, real || weight === "Head" ? conform(g) : g, material, weight);
  }
  if (real) {
    line("CupidBow", [[-23, 38, .1, .64], [-6, 40, .7, 2.5], [0, 39, .9, 1.7], [6, 40, .7, 2.5], [23, 38, .1, .64]], lips, jaw);
    line("LipShadow", [[-22, 38, .4, .42], [0, 37.2, 2.2, .56], [22, 38, .4, .42]], ink, jaw);
    line("LowerLip", [[-19, 37, .2, .84], [0, 34, .6, 3.4], [19, 37, .2, .84]], lips, jaw);
  } else {
    const smile = Array.from({ length: 7 }, (_, i) => {
      const t = (i - 3) / 3;
      return [15 * t, 28 + 1.5 * t * t, 76.6 - 3.2 * t * t, .47 - .23 * t * t];
    });
    line("CupidBow", smile.map(([x, y, z, r]) => [x, y + r * 1.55, z - .72, 2 * r]), lips, jaw);
    line("LipShadow", smile, finish(c, "#9c4e53"), jaw);
  }
  for (const { d, side } of c.sides) {
    const ear = (name, xyz, size, mat) => put(c, features, side + name, oval(c, hd(...xyz), sizes(...size)), mat, "Head");
    ear("Auricle", [83 * d, eyeY - 11, 3], [14, 24, 10], skinMat);
    ear("Concha", [87 * d, eyeY - 10, 10], [7, 15, 4.6], lips);
    ear("Tragus", [83 * d, eyeY - 14, 13], [4, 7, 3], skinMat);
    const width = real ? 17.8 : 24, height = real ? 6.8 : 15.7, irisR = real ? 6.6 : 12.2, irisH = real ? 6.25 : 14.5;
    function eyePoint(t, rise, depth) {
      return [d * (eyeX + t * width), eyeY + rise + (real ? 1.65 : 3) * t, depth];
    }
    const opening = t => Math.pow(1.012 - t * t, real ? .88 : .72) * (real ? 1 - .14 * t : 1);
    const scleraRows = Array.from({ length: 13 }, (_, j) => {
      const t = (j - 6) / 6, f = opening(t);
      return [...hd(...eyePoint(t, 0, .19)), height * f * h, (.5 + .87 * f) * h];
    });
    put(c, features, side + "Sclera", conform(loftRibbon(c, scleraRows, [0, 1, 0], detailed ? 12 : 8, 1)),
      finish(c, "#fff7f4"), "Head");
    const iris = conform(loftClosed(c, [[...hd(d * eyeX, eyeY, -.3), irisR * h * .97, irisH * h * .97],
      [...hd(d * eyeX, eyeY, 1.92), irisR * h, irisH * h]], detailed ? 48 : 24, { across: [1, 0, 0] }));
    const { position, uv } = iris.attributes;
    const start = position.count - 1 - (detailed ? 48 : 24);
    for (let i = 0; i < position.count; i++) {
      if (i < start) uv.setXY(i, uv.getX(i) * .11, uv.getY(i) * .11);
      else uv.setXY(i, .5 + (position.getX(i) / (c.unit * h) - d * eyeX) / (2 * irisR),
        .5 + ((position.getY(i) / c.unit - c.chin) / h - eyeY) / (2 * irisH));
    }
    put(c, features, side + "Iris", iris, finish(c, "#ffffff", "iris"), side + "Eye");
    for (const upper of [true, false]) {
      const arc = Array.from({ length: 9 }, (_, j) => {
        const t = (j - 4) / 4, f = opening(t);
        return [...eyePoint(t, height * f * (upper ? 1 : -.95), .72), upper ? .65 + ease(.6 + .52 * t) * (real ? .58 : 2.4) : .3 + .27 * f, .86];
      });
      if (upper) arc.push([...eyePoint(1.11, 1.8, .62), real ? .7 : 1.6, .81], [...eyePoint(real ? 1.21 : 1.35, real ? 3 : 7.8, .18), .29, .45]);
      line(side + (upper ? "UpperLash" : "LowerLash"), arc, ink);
    }
    const brow = height + (real ? 5.5 : 0);
    line(side + "Brow", [[...eyePoint(-.91, brow + 8, .45), real ? .96 : 1.38],
      [...eyePoint(-.44, brow + 11, .51), real ? 1.48 : 1.95], [...eyePoint(.26, brow + 13, .5), real ? 1.3 : 1.75],
      [...eyePoint(.97, brow + 9, .31), real ? .43 : .59]], real ? finish(c, palette.hair_root) : ink);
    if (detailed) line(side + "LidCrease", [[...eyePoint(-.82, height * .6 + 5, .2), .48],
      [...eyePoint(.1, height + 5, .27), .62], [...eyePoint(.87, height * .56 + 4, .16), .48]], lips);
  }
}
