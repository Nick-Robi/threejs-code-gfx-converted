function paddedPanel(part, fabric, x, y, z, width, height, depth, warp) {
  const a = width / 2, b = height / 2, c = depth / 2, bevel = Math.min(a, b, c) * 0.49;
  part.sweep(fabric, [
    [x, y - b, z, a - bevel, c - bevel], [x, y - b + bevel, z, a, c],
    [x, y + b - bevel, z, a, c], [x, y + b, z, a - bevel, c - bevel],
  ], 0.42, 12, null, warp);
}

function wearable(model, name, y, z) {
  const group = new model.THREE.Group();
  group.name = "T2A_Part_" + name;
  if (model.character) group.position.set(0, y * model.unit, z * model.unit);
  model.assembly.add(group);
  return group;
}

function acrossCenter(half) {
  return half.slice(1).reverse().map(([x, y, z]) => [-x, y, z]).concat(half);
}

function fitHat(model) {
  const { detailed, character, pilot } = model;
  const w = character ? 1 + (model.depth - 1) * 0.76 : 1;
  const group = wearable(model, "Hat", 1699, 0);
  const hat = component(model, "OfficerCap", "Head", group);
  const crown = [[9, 105, 121, 0], [28, 109, 124, 0], [51, 123, 132, 4],
    [75, 132, 142, 9], [89, 126, 139, 10], [106, 105, 114, 8], [119, 62, 70, 3], [122, 22, 29, 0]];
  const cant = (p, u, v) => { p.y += v * (Math.min(p.y * 0.24, (122 - p.y) * 0.31) + 3); };
  hat.sweep("shell", crown.map(([y, a, b, z]) => [0, y, z, a * w, b]), 0.9, 32, null, cant);
  hat.sweep("trim", [[0, 1, 0, 108 * w, 124], [0, 7, 0, 110 * w, 126],
    [0, 31, 0, 114 * w, 129], [0, 35, 0, 114 * w, 128]], 0.89, 32, null, cant);
  const bill = [[0, -4, 104, 106 * w, 90], [0, 1, 104, 110 * w, 94], [0, 8, 104, 106 * w, 92]];
  const arch = (p, u, v) => { p.y -= 24 * u * u + 9 * v; };
  hat.sweep("ink", bill, 0.82, 32, null, arch);
  const pin = component(model, "WingPin", "Head", group);
  pin.bead("brass", 0, 74, 143, 27, 29, 10);
  pin.bead("ink", 0, 74, 151, 19, 21, 6);
  if (detailed) pin.cord("ivory", acrossCenter([[0, 86, 156], [12, 71, 157]]), 3.2, [0, 0, 1]);
  for (const sign of [-1, 1]) {
    const wing = [[14, 73, 146, 10], [38, 78, 143, 12], [63, 91, 138, 4]];
    pin.sweep("brass", wing.map(([x, y, z, r]) => [sign * x * w, y, z, r, 5]), 0.6, 8, [0, 1, 0]);
    if (detailed) {
      hat.bead("brass", sign * 109 * w, 15, 25, 7, 11, 12);
    }
    if (character && pilot) {
      const radio = component(model, sign > 0 ? "LeftRadio" : "RightRadio", "Head", group);
      radio.cord("brass", [[sign * 107 * w, 21, 0], [sign * 122 * w, -17, 0],
        [sign * 124 * w, -62, 0]], 7, [0, 0, 1]);
      radio.bead("ink", sign * 105 * w, -63, 0, 26, 53, 43);
      radio.bead("trim", sign * 127 * w, -63, 0, 12, 42, 34);
      if (detailed && sign < 0) {
        radio.cord("ink", [[-131 * w, -67, 8], [-121 * w, -103, 63], [-92 * w, -117, 100], [-43, -115, 120]], 4, [0, 1, 0]);
        radio.bead("ink", -43, -115, 120, 18, 10, 10);
      }
    }
  }
  if (!detailed) return;
  const piping = [[0, 73, 10, 134 * w, 143], [0, 79, 11, 134 * w, 144]];
  hat.sweep("ink", piping, 0.9, 32, null, cant);
  const edge = Array.from({ length: 19 }, (_, i) => {
    const angle = Math.PI * i / 18;
    const u = Math.sign(Math.cos(angle)) * Math.abs(Math.cos(angle)) ** 0.82, v = Math.sin(angle) ** 0.82;
    return [104 * w * u, 8 - 24 * u * u - 9 * v, 104 + 88 * v];
  });
  hat.cord("brass", edge, 2.3, [0, 1, 0]);
}

function shoulderStraps(model, group) {
  const { character, detailed } = model;
  const d = character ? model.depth : 1, w = character ? model.width : 1;
  const harness = component(model, "Harness", "Chest", group);
  const worn = [
    [91, 363, 0, 33], [102, 405, -20, 33], [124, 451, -48, 32],
    [132, 474, -94, 32], [135, 477, -130, 32], [134, 467, -168, 32],
    [123, 431, -199, 31], [109, 372, -231, 30], [99, 310, -246, 28],
    [104, 255, -237, 26], [121, 201, -216, 21], [148, 155, -188, 17],
    [167, 132, -146, 16], [169, 100, -88, 16], [152, 71, -29, 16], [123, 61, 19, 16],
  ];
  const hanging = [
    [79, 395, 11, 31], [78, 408, -34, 33], [83, 393, -69, 33], [93, 343, -88, 32],
    [105, 280, -98, 30], [115, 204, -96, 26], [118, 146, -81, 21],
    [127, 102, -60, 15], [133, 71, -23, 15], [122, 61, 17, 15],
  ];
  for (const sign of [-1, 1]) {
    const rows = (character ? worn : hanging).map(([x, y, z, r]) => [sign * x * w, y, z * d, r, 10]);
    harness.sweep("twill", rows, 0.49, 12, [1, 0, 0]);
    const [x, y, z] = rows[character ? 8 : 4];
    paddedPanel(harness, "ink", x, y, z - 8, 57, 49, 15);
    paddedPanel(harness, "brass", x, y, z - 17, 38, 29, 10);
    paddedPanel(harness, "ink", x, y, z - 24, 25, 14, 6);
    if (!detailed) continue;
    const web = rows.slice(1, character ? 10 : 7).map(([a, b, c]) => [a, b, c, 10, 12]);
    harness.sweep("trim", web, 0.52, 8, [1, 0, 0]);
  }
  if (character && detailed) {
    paddedPanel(harness, "ink", 0, 250, -247 * d, 211 * w, 23, 13, (p, u) => { p.z += u * u * 13; });
    paddedPanel(harness, "brass", 21 * w, 250, -254 * d, 46, 37, 14);
    paddedPanel(harness, "leather", 21 * w, 250, -261 * d, 25, 24, 8);
  }
}

function fitBackpack(model) {
  const { character, detailed } = model;
  const group = wearable(model, "Backpack", 1045, -119 * model.depth);
  if (character) group.rotation.y = Math.PI;
  const body = component(model, "Rucksack", "Chest", group);
  const web = component(model, "Compression", "Chest", group);
  const base = [[0, 18, 88, 137, 78], [0, 43, 90, 161, 89], [0, 90, 92, 169, 94],
    [0, 196, 93, 167, 94], [0, 272, 92, 157, 90], [0, 340, 90, 165, 92],
    [0, 400, 85, 154, 85], [0, 441, 82, 131, 68], [0, 451, 79, 99, 48]];
  body.sweep("shell", base, 0.55, 24);
  body.sweep("trim", [[0, 0, 92, 141, 75], [0, 10, 92, 159, 88], [0, 38, 92, 172, 97],
    [0, 71, 92, 172, 100]], 0.52, 24, null, (p, u, v, i) => { if (i === 3) p.y += 17 * u * u; });
  const lid = [[0, 347, 104, 161, 100], [0, 372, 102, 173, 111],
    [0, 417, 101, 167, 105], [0, 450, 99, 139, 91], [0, 465, 99, 97, 65]];
  const flap = (p, u, v, i) => { p.y -= Math.max(v, 0) * (1 - u * u) * (4 - i) * 10; };
  body.sweep("shell", lid, 0.56, 28, null, flap);
  body.sweep("trim", [[0, 344, 104, 164, 103], [0, 354, 104, 168, 108]], 0.56, 28, null,
    (p, u, v) => flap(p, u, v, 0));
  const handle = [[-61, 415, 45], [-56, 471, 43], [-42, 495, 43], [-22, 503, 43],
    [22, 503, 43], [42, 495, 43], [56, 471, 43], [61, 415, 45]];
  body.cord("ink", handle, 17, [0, 0, 1], 10);
  body.cord("leather", handle.slice(2, 6), 19, [0, 0, 1], 13);
  const pocket = component(model, "BellowsPocket", "Chest", group);
  const pouch = [[0, 62, 170, 103, 35], [0, 77, 174, 124, 48], [0, 105, 182, 129, 49],
    [0, 189, 182, 128, 46], [0, 224, 170, 116, 39], [0, 233, 169, 90, 31]];
  pocket.sweep("shell", pouch, 0.43, 24);
  const track = [[-123, 112, 208], [-122, 174, 207], [-106, 202, 211],
    [-75, 213, 215], [75, 213, 215], [106, 202, 211], [122, 174, 207], [123, 112, 208]];
  pocket.cord("ink", track, 6, [0, 0, 1]);
  paddedPanel(pocket, "leather", 0, 151, 230, 68, 68, 8, (p, u, v, i) => {
    p.y += Math.abs(u) * (i < 2 ? 1 : -1) * 17;
  });
  pocket.cord("ivory", acrossCenter([[0, 164, 235], [19, 141, 235]]), 4, [0, 0, 1]);
  for (const sign of [-1, 1]) {
    const x = sign * 92;
    const cinch = [[x, 213, 195], [x, 246, 189], [x, 300, 190], [x, 330, 205],
      [x, 377, 211], [x, 414, 205], [x, 448, 181], [x, 466, 134], [x, 467, 91],
      [x, 460, 48], [x, 444, 21], [x, 409, 13], [x, 375, 31]];
    web.sweep("trim", cinch.map(p => [...p, 16, 5]), 0.35, 8, [1, 0, 0]);
    paddedPanel(web, "ink", x, 275, 190, 47, 58, 31);
    paddedPanel(web, "brass", x, 275, 206, 32, 39, 9);
    paddedPanel(web, "ink", x, 275, 212, 19, 22, 7);
    const tube = sign * 169;
    paddedPanel(body, "twill", tube, 149, 90, 83, 168, 131);
    paddedPanel(web, "trim", tube, 211, 90, 87, 27, 135);
    if (!detailed) continue;
    paddedPanel(body, "twill", sign * 75, 235, 4, 113, 325, 39);
    for (let i = 0; i < 4; i++) {
      paddedPanel(body, "ink", sign * 75, 119 + 74 * i, -13, 96, 39, 14);
    }
    web.cord("ink", [[sign * 153, 267, 28], [sign * 168, 270, 62], [sign * 169, 267, 120],
      [sign * 140, 263, 164], [sign * 84, 258, 184]], 11, [0, 1, 0], 5);
    paddedPanel(web, "leather", x, 388, 214, 39, 51, 9);
    web.bead("brass", x, 386, 219, 6, 6, 4);
    pocket.cord("brass", [[sign * 43, 211, 215], [sign * 46, 193, 224], [sign * 51, 178, 230]], 4, [1, 0, 0]);
    paddedPanel(pocket, "ink", sign * 52, 173, 232, 14, 31, 10);
  }
  if (detailed) {
    const pleat = [[0, 224, 210], [84, 223, 206], [116, 203, 202], [130, 172, 205], [133, 118, 205], [132, 84, 190]];
    pocket.cord("leather", acrossCenter(pleat), 3, [0, 0, 1]);
    const welt = [[0, 54, 189], [94, 54, 188], [144, 63, 173], [168, 68, 138],
      [173, 72, 94], [170, 66, 43], [153, 58, 17]];
    body.cord("ink", acrossCenter(welt), 3.5, [0, 1, 0]);
    const bottle = component(model, "Thermos", "Chest", group);
    const flask = [[200, 28], [227, 37], [304, 37], [314, 34], [326, 23]];
    bottle.sweep("brass", flask.map(([y, r]) => [179, y, 88, r, r]), 1, 16);
    bottle.sweep("ink", [[179, 321, 88, 28, 28], [179, 357, 88, 28, 28], [179, 362, 88, 24, 24]]);
    paddedPanel(web, "leather", -168, 248, 90, 73, 65, 108);
    body.cord("ivory", [[-58, 372, 211], [0, 358, 217], [58, 372, 211]], 4, [0, 1, 0]);
    for (let j = 0; j < 5; j++) paddedPanel(pocket, "trim", (j - 2) * 44, 98, 227, 32, 24, 11);
  }
  shoulderStraps(model, group);
}

function dressTorso(model) {
  const { width: w, depth: d, pilot, detailed } = model;
  const pelvis = component(model, "Waist", "Hips");
  pelvis.sweep("twill", [[0, 840, -12, 96 * w, 79 * d], [0, 882, -9, 171 * w, 113 * d],
    [0, 944, -4, 184 * w, 117 * d], [0, 1015, -6, 157 * w, 101 * d]], 0.8, 24);
  const body = component(model, "FlightJacket", (x, y) => y < 1170 ?
    blendJoint("Hips", "Spine", (y - 990) / 150) : blendJoint("Spine", "Chest", (y - 1170) / 170));
  const profile = [
    [974, 174, 111, -3], [993, 185, 117, -3], [1043, 180, 114, 0], [1091, 171, 109, 0],
    [1106, 163, 107, -2], [1129, 169, 111, -4], [1172, 157, 105, -4], [1240, 173, 115, -3],
    [1310, 190, 124, 1], [1376, 211, 128, 0], [1414, 216, 120, -3], [1456, 207, 104, -5],
    [1483, 181, 94, -4], [1504, 124, 78, 0], [1510, 88, 72, 0],
  ];
  const rows = profile.map(([y, a, c, z]) => [0, y, z, a * w, c * d]);
  body.sweep("shell", rows, 0.81, 28, null, (p, u, v, i) => {
    if (i > 2 && i < 8) p.y += 9 * Math.sin(4 * u + i) * Math.abs(v);
    if (i < 3) p.y -= (pilot ? 4 : 28) * Math.max(0, -v);
  });
  body.sweep("ink", [[0, 1014, 0, 186 * w, 119 * d], [0, 1022, 0, 189 * w, 121 * d],
    [0, 1070, 0, 179 * w, 117 * d], [0, 1077, 0, 175 * w, 113 * d]], 0.79, 28);
  const zip = rows.slice(3, 13).map(([, y, z, , c]) => [0, y, z + c + 1]);
  body.cord("twill", zip, 12, [1, 0, 0], 5);
  if (detailed) {
    const belt = component(model, "UtilityBelt", "Hips");
    body.cord("brass", zip.map(([x, y, z], i) => [x, y + (i === 0 ? 4 : i === zip.length - 1 ? -4 : 0), z + 5]), 2, [1, 0, 0]);
    paddedPanel(body, "leather", 0, 1385, 128 * d, 17, 47, 14);
    for (const sign of [-1, 1]) {
      const seam = rows.slice(0, 13).map(([, y, z, a, c]) => [sign * a * 0.69, y, z + 0.854 * c]);
      body.cord("twill", seam, 3, [1, 0, 0]);
      const pocket = (p, u) => { p.z -= sign * u * 10 * d; p.y += u * sign * 7; };
      paddedPanel(belt, "leather", sign * 104 * w, 1034, 105 * d, 72, 91, 32, pocket);
      paddedPanel(belt, "twill", sign * 104 * w, 1050, 120 * d, 76, 40, 18, pocket);
      belt.bead("brass", sign * 104 * w, 1045, 130 * d, 7, 7, 4);
      body.cord("ink", [[sign * 57 * w, 1120, 106 * d], [sign * 84 * w, 1163, 96 * d],
        [sign * 117 * w, 1218, 85 * d]], 6, [0, 0, 1]);
      if (model.spec.accessory !== "backpack") {
        const placket = rows.slice(3, 10).map(([, y, z, a, c]) => [sign * a * 0.53, y, z - c * 0.93]);
        body.cord("twill", placket, 3, [1, 0, 0]);
      }
    }
    if (model.spec.accessory !== "backpack") {
      const yoke = [[0, 1344, -129], [57, 1361, -127], [111, 1380, -117], [152, 1394, -99], [183, 1406, -72]];
      body.cord("twill", acrossCenter(yoke).map(([x, y, z]) => [x * w, y, z * d]), 7, [0, 1, 0], 5);
      body.cord("trim", acrossCenter(yoke.slice(0, 4)).map(([x, y, z]) => [x * w, y + 4, z * d - 4]), 3, [0, 1, 0]);
    }
    paddedPanel(belt, "brass", 0, 1046, 123 * d, 75, 56, 14);
    paddedPanel(belt, "ink", 0, 1046, 131 * d, 54, 34, 6);
    paddedPanel(belt, "trim", 8, 1046, 135 * d, 9, 33, 6);
  }
  const neck = component(model, "Throat", (x, y) => blendJoint("Neck", "Head", (y - 1520) / 76));
  neck.sweep("skin", [[0, 1460, 0, 72 * d, 68], [0, 1520, 4, 56 * d, 58],
    [0, 1560, 7, 54 * d, 53], [0, 1600, 15, 69 * d, 66]], 1, 20);
  const collar = component(model, pilot ? "Shearling" : "Cowl", "Chest");
  const fabric = pilot ? "ivory" : "trim";
  const wrap = [[0, 1454, 0, 105, 101], [0, 1475, 0, 122, 113], [0, 1517, 0, 111, 101], [0, 1538, 0, 77, 82]];
  const scarf = (p, u, v) => { p.y += 16 * u - (pilot ? 27 : 15) * v; };
  collar.sweep(fabric, wrap.map(([x, y, z, a, c]) => [x, y, z, a * d, c * d]), 1, 24, null, scarf);
  if (detailed) {
    collar.sweep(pilot ? "leather" : "twill", [[0, 1491, 0, 121 * d, 112 * d],
      [0, 1505, 0, 118 * d, 109 * d]], 1, 24, null, scarf);
    for (const s of [-1, 1]) {
      const wing = [[17, 1338, 129, 9], [46, 1350, 128, 12], [79, 1360, 123, 3]];
      collar.sweep("ivory", wing.map(([x, y, z, r]) => [s * x * w, y, z * d, r, 6]), 0.6, 8, [0, 1, 0]);
    }
  }
}

function dressLimbs(model, { sign, side, reach }) {
  const { depth: d, width: w, detailed, pilot } = model;
  const shoulder = component(model, side + "Epaulet", side + "UpperArm");
  const gauntlet = component(model, side + "Cuff", side + "LowerArm");
  function band(part, fabric, start, length, a, b) {
    const rings = [[0, a - 3], [3, a], [length - 3, b], [length, b - 3]];
    part.sweep(fabric, rings.map(([i, r]) => {
      const x = start + i, z = x < 310 ? -x * 0.065 : -20 + (x - 310) * 0.103;
      return [sign * (reach + x), 1448 - x * 0.043, z, r * d, r * d];
    }), 0.91, 16, [0, 1, 0]);
  }
  band(shoulder, pilot ? "ivory" : "twill", 66, 57, 81, 73);
  band(gauntlet, "ink", 533, 42, 53, 42);
  if (detailed) {
    band(shoulder, "trim", 84, 16, 82, 79);
    band(gauntlet, "trim", 539, 13, 54, 52);
    const badge = sign * (reach + 94);
    shoulder.bead("ink", badge, 1445, 71 * d, 35, 37, 9);
    shoulder.bead("brass", badge, 1445, 79 * d, 24, 25, 6);
    shoulder.bead("twill", badge, 1445, 83 * d, 16, 17, 6);
    if (sign === 1) {
      const watch = sign * (reach + 496);
      band(gauntlet, "leather", 479, 32, 52, 49);
      gauntlet.bead("brass", watch, 1429, 48 * d, 27, 28, 11);
      gauntlet.bead("ink", watch, 1429, 56 * d, 21, 22, 6);
      gauntlet.cord("ivory", [[watch - 12, 1427, 61 * d], [watch, 1429, 62 * d],
        [watch + 5, 1442, 61 * d]], 2, [0, 0, 1]);
    }
    const cargo = component(model, side + "Cargo", side + "UpperLeg");
    paddedPanel(cargo, "shell", sign * 189 * w, 741, 12, 46, 162, 136);
    paddedPanel(cargo, "ink", sign * 201 * w, 800, 12, 32, 57, 142);
    paddedPanel(cargo, "trim", sign * 216 * w, 767, 22, 12, 49, 30);
    cargo.cord("leather", [[sign * 124 * w, 655, 103 * d], [sign * 148 * w, 734, 96 * d],
      [sign * 151 * w, 801, 98 * d], [sign * 158 * w, 852, 91 * d]], 4, [1, 0, 0]);
  }
  const gaiter = component(model, side + "Gaiter", side + "LowerLeg");
  const x = sign * 132 * w;
  gaiter.sweep("leather", [[x, 121, -2, 65 * w, 70 * d], [x, 182, 0, 67 * w, 77 * d],
    [x, 220, 0, 74 * w, 82 * d], [x, 238, -4, 69 * w, 79 * d]], 0.78, 16);
  gaiter.sweep("trim", [[x, 193, 0, 76 * w, 85 * d], [x, 210, 0, 79 * w, 87 * d]], 0.8, 16);
  const boot = component(model, side + "Boot", (px, y, z) => z > 82 ?
    blendJoint(side + "Foot", side + "Toes", (z - 82) / 88) :
    blendJoint(side + "Foot", side + "LowerLeg", (y - 101) / 80));
  const sole = [[0, 67, 138, 53], [8, 76, 144, 53], [29, 77, 146, 53], [43, 74, 142, 53]];
  const toe = [[33, 73, 142, 53], [56, 73, 139, 53], [81, 70, 127, 48], [99, 66, 99, 27],
    [124, 62, 82, 8], [142, 58, 73, 1], [169, 56, 65, -1]];
  const last = rows => rows.map(([y, a, b, z]) => [x + sign * z * 0.12, y, z, a * w, b]);
  const curve = (p, u, v) => { p.x += sign * v * 10; p.y += Math.max(v - 0.65, 0) ** 2 * 85; };
  boot.sweep("ink", last(sole), 0.64, 24, null, curve);
  boot.sweep("leather", last(toe), 0.68, 24, null, curve);
  if (!detailed) return;
  boot.sweep("ivory", last([[27, 81, 150, 53], [38, 81, 149, 53]]), 0.64, 24, null, curve);
  boot.sweep("ink", last([[39, 73, 141, 55], [48, 76, 143, 55], [59, 75, 142, 54], [78, 72, 133, 50]]),
    0.68, 24, null, (p, u, v, i) => {
      curve(p, u, v);
      if (i > 0 && v < 0.78) p.y -= Math.min(1, (0.78 - v) / 0.4) * [0, 0, 6, 21][i];
    });
  function instep(y, u) {
    const i = toe.findIndex(row => row[0] > y);
    const lower = toe[i - 1], t = (y - lower[0]) / (toe[i][0] - lower[0]);
    const [, a, b, z] = lower.map((n, j) => n + (toe[i][j] - n) * t);
    const v = (1 - Math.abs(u) ** (2 / 0.68)) ** 0.34;
    const p = { x: x + sign * z * 0.12 + u * a * w, y, z: z + b * v + 2 };
    curve(p, u, v);
    return [p.x, p.y, p.z];
  }
  for (let i = 0; i < 5; i++) {
    const y = 89 + 13 * i;
    for (const direction of [-1, 1]) {
      const anchor = instep(y, direction * 0.61);
      boot.bead("brass", ...anchor, 6, 6, 5);
      if (i < 4) {
        const lace = [0, 0.25, 0.5, 0.75, 1].map(t => instep(y + t * 13, (1 - 2 * t) * direction * 0.61));
        boot.cord(direction === 1 ? "trim" : "ivory", lace, 3, [0, 1, 0]);
      }
    }
  }
  boot.cord("ink", [[x, 56, -83], [x, 107, -70], [x, 158, -74], [x, 174, -70]], 12, [1, 0, 0], 5);
}
