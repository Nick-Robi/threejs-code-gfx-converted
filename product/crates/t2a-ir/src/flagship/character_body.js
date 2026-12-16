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
    bone(side + "Eye", "Head", hd(d * c.eyeX, c.eyeY, 76));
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
  const length = [67, 77, 85, 79, 64][i];
  const t = [0, .43, .75, 1][j];
  return [d * (c.shoulder + (i ? 591 + length * t : 534 + length * t)), c.y(1362) - t * t * (i ? 6 : 14),
    i ? (2.5 - i) * (18 + 5 * t) : 23 + 44 * t];
}

function sculptBody(c) {
  const { y, width, hip, waist, chest, shoulder, body, skinMat, detailed } = c;
  const skin = (name, g, weights) => put(c, body, name, g, skinMat, weights);
  const count = detailed ? 24 : 16;
  c.trunk = [[878, 96 * hip, 68, -7], [917, 157 * hip, 98, -12], [956, 163 * hip, 102, -10],
    [1000, 148 * hip, 92, -2], [1042, 130 * waist, 86, 2], [1108, 111 * waist, 75, 7],
    [1160, 123 * chest, 81, 4], [1212, 133 * chest, 91, 4], [1262, 147 * chest, 105, 9],
    [1307, 148 * chest, 89, -3], [1350, Math.max(135 * chest, shoulder * .86), 76, -8],
    [1376, shoulder * .91, 63, -7], [1390, shoulder * .64, 52, -7], [1404, 49, 41, -5],
    [1426, 37, 37, -3], [1477, 43, 44, 1]];
  c.torso = (low, high, margin = 0) => c.trunk.filter(r => r[0] >= low && r[0] <= high)
    .map(([h, w, depth, z]) => [0, y(h), z, w + margin, depth + margin]);
  c.trunkWeight = p => {
    const h = p.y / y(1), side = p.x > 0 ? "L" : "R";
    const pairs = blendBands(h, [[955, "Hips"], [1095, "Spine"], [1225, "Chest"], [1354, "UpperChest"], [1420, "Neck"], [1470, "Head"]]);
    const front = h > 1120, soft = .27 * Math.exp(-(((h - (front ? 1257 : 939)) / 51) ** 2)) * saturate((front ? p.z : -p.z) / 88);
    return [...pairs.map(([name, w]) => [name, w * (1 - soft)]), [(front ? "Bust_" : "Glute_") + side, soft]];
  };
  skin("Torso", loftClosed(c, smoothRows(c.torso(0, 1500), detailed ? 2 : 1), count), c.trunkWeight);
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
    arm.arm = [[-50, 1355, -4, 34], [0, 1362, -2, 51], [48, 1366, -1, 48], [130, 1366, -4, 43],
      [222, 1366, -8, 34], [259, 1365, -10, 32], [275, 1364, -10, 33], [309, 1365, -8, 37],
      [353, 1365, -5, 39], [465, 1364, -1, 27], [516, 1364, 0, 22]]
      .map(([x, h, z, r]) => [d * (shoulder + x), y(h), z, Math.min(53, r * width), r * width * .92]);
    skin(side + "Arm", loftRibbon(c, arm.arm, [0, 1, 0], detailed ? 16 : 10), arm.armWeight);
    const palm = [[502, 20, 23], [536, 19, 31], [567, 17, 39], [592, 13, 35], [600, 8, 29]]
      .map(([x, w, r]) => [d * (shoulder + x), y(1363), 0, w, r]);
    skin(side + "Palm", loftRibbon(c, palm, [0, 1, 0], detailed ? 10 : 8), limb("Hand"));
    for (const [i, name] of ["Thumb", "Index", "Middle", "Ring", "Little"].entries()) {
      const path = [0, 1, 2, 3].map((j) => [...fingerAt(c, d, i, j), [10, 8, 7, 4.4][j], [9, 8, 6, 4][j]]);
      const joints = i ? ["Proximal", "Intermediate", "Distal"] : ["Metacarpal", "Proximal", "Distal"];
      const bands = [[Math.abs(path[0][0]) - 8, limb("Hand")], ...joints.map((j, k) => [Math.abs(path[k][0]) + 7, side + name + j])];
      skin(side + name + "Digit", loftRibbon(c, path, [0, 1, 0], detailed ? 8 : 6), p => blendBands(Math.abs(p.x), bands));
    }
    skin(side + "Instep", oval(c, [d * 81 * hip, y(57), 51], [38 * hip, y(22), 94], detailed ? 12 : 8),
      p => blendBands(p.z, [[70, limb("Foot")], [135, limb("Toes")]]));
    if (detailed) skin(side + "Clavicle", loftRibbon(c, [[d * 16, y(1363), 58, 3, 4],
      [d * 80, y(1374), 45, 6, 6], [d * shoulder * .86, y(1376), 7, 3, 3]], [0, 1, 0]), "UpperChest");
  }
}

function sculptFace(c) {
  const { T, hd, h, real, body, skinMat, detailed, palette, eyeX, eyeY } = c;
  const features = part(c, "Face");
  const ink = finish(c, palette.outline), lips = finish(c, real ? "#aa5352" : "#c76f6d");
  const sizes = (a, b, d) => [a * h, b * h, d * h];
  const rows = [[0, 61, 4, 6], [4, 56, 12, 14], [13, 43, 28, 28], [25, 23, 48, 50],
    [39, 11, 60, 65], [58, 2, 72, 77], [76, -3, 79, 84], [100, -6, 83, 89],
    [129, -7, 87, 92], [160, -8, 89, 91], [186, -9, 85, 85], [206, -12, 70, 69],
    [218, -13, 51, 51], [229, -13, 25, 26], [232, -13, 9, 9]]
    .map(([y, z, rx, rz]) => [...hd(0, y, z), rx * h, rz * h]);
  const noseY = real ? 65 : 52;
  function sculpt(p, angle) {
    const x = p.x / h, y = (p.y - c.chin) / h;
    const gauss = (u, v) => Math.exp(-u * u - v * v);
    const tip = gauss(x / (real ? 12 : 8), (y - noseY) / 8);
    const bridge = gauss(x / 10, (y - noseY - 14) / (real ? 30 : 20));
    const socket = gauss((Math.abs(x) - eyeX) / 23, (y - eyeY) / 12);
    const cheeks = gauss((Math.abs(x) - 46) / 25, (y - eyeY + 22) / 17);
    p.z += h * Math.max(0, Math.cos(angle)) * ((real ? 16 : 6) * tip + (real ? 10 : 5.5) * bridge - 6 * socket + 4 * cheeks);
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
  function line(name, path, material, weight = "Head") {
    const rows = path.map(([x, y, z, radius, depth]) => [...hd(x, y, z), h * radius, h * (depth ?? radius)]);
    put(c, features, name, loftRibbon(c, rows, [0, 1, 0], detailed ? 6 : 4), material, weight);
  }
  if (real) {
    line("CupidBow", [[-22, 38, 71, .64], [-5, 38, 75, 2.4], [0, 37, 75.8, .86], [5, 38, 75, 2.4], [22, 38, 71, .64]], lips, jaw);
    line("LipShadow", [[-22, 37, 72, .42], [0, 36.6, 76.7, .68], [22, 37, 72, .42]], ink, jaw);
    line("LowerLip", [[-18, 36, 73, .84], [0, 33, 75, 3.4], [18, 36, 73, .84]], lips, jaw);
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
    if (real) ear("Ala", [d * 9, 62, 84], [7.6, 5, 6], skinMat);
    const width = real ? 18 : 24, height = real ? 7.5 : 15.7, irisR = real ? 7.6 : 12.2, irisH = real ? 7.6 : 14.5;
    function eyePoint(t, rise, extra) {
      return [d * (eyeX + t * width), eyeY + rise + 3 * t, 78.5 - t * 9.6 - 6 * t * t + extra];
    }
    const scleraRows = Array.from({ length: 13 }, (_, j) => {
      const t = (j - 6) / 6, f = Math.pow(1.018 - t * t, .75);
      return [...hd(...eyePoint(t, 0, -2.4)), height * f * h, (4.1 + 3 * f) * h];
    });
    put(c, features, side + "Sclera", loftRibbon(c, scleraRows, [0, 1, 0], detailed ? 12 : 8, 1),
      finish(c, "#fff7f4"), "Head");
    const iris = loftClosed(c, [[...hd(d * eyeX, eyeY, 79.5), irisR * h * .93, irisH * h * .93],
      [...hd(d * eyeX, eyeY, 85.3), irisR * h, irisH * h]], detailed ? 48 : 24, {
      across: [1, 0, 0], warp: p => { p.z -= .43 * d * (p.x - d * eyeX * h); }
    });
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
        const t = (j - 4) / 4, f = Math.pow(1.01 - t * t, .72);
        return [...eyePoint(t, height * f * (upper ? 1 : -.95), 5.3), upper ? .72 + ease(.6 + .52 * t) * (real ? 1 : 2.4) : .36 + .35 * f, 1.2];
      });
      if (upper) arc.push([...eyePoint(1.16, 2.3, 5.3), 1.6, .95], [...eyePoint(1.37, real ? 4 : 7.8, 5.6), .29, .45]);
      line(side + (upper ? "UpperLash" : "LowerLash"), arc, ink);
    }
    const brow = height + (real ? 5.5 : 0);
    line(side + "Brow", [[...eyePoint(-.91, brow + 8, 5), real ? .96 : 1.38],
      [...eyePoint(-.44, brow + 11, 5), real ? 1.48 : 1.95], [...eyePoint(.26, brow + 13, 5), real ? 1.3 : 1.75],
      [...eyePoint(.97, brow + 9, 4), real ? .43 : .59]], real ? finish(c, palette.hair_root) : ink);
    if (detailed) line(side + "LidCrease", [[...eyePoint(-.82, height * .6 + 5, 4), .48],
      [...eyePoint(.1, height + 5, 4), .62], [...eyePoint(.87, height * .56 + 4, 4), .48]], lips);
  }
}
