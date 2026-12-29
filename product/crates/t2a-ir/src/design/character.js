function buildAsset(THREE, spec, detailed) {
  const scene = new THREE.Scene();
  const assembly = new THREE.Group();
  assembly.name = "T2A_Assembly";
  scene.add(assembly);
  const character = spec.kind === "character";
  const width = { slim: 0.9, regular: 1, broad: 1.17 }[spec.build];
  const model = {
    THREE, spec, detailed, assembly, character, width, depth: 1 + (width - 1) * 0.65,
    unit: character ? spec.height / 1800 : 0.001, pilot: spec.style === "pilot",
    palette: expeditionPalette(THREE, spec, detailed), components: [], bones: [], joints: new Map(),
  };
  if (character) {
    makeRig(model);
    dressTorso(model);
    sculptHead(model);
    for (const arm of model.sides) {
      sculptLimbs(model, arm);
      sculptGlove(model, arm);
      dressLimbs(model, arm);
    }
  }
  if (spec.accessory === "backpack") fitBackpack(model);
  if (spec.accessory === "hat") fitHat(model);
  for (const finish of model.components) finish();
  scene.updateMatrixWorld(true);
  if (character) {
    const skeleton = new THREE.Skeleton(model.bones);
    scene.traverse(node => {
      if (node.isSkinnedMesh) node.bind(skeleton, node.matrixWorld);
    });
    skeleton.update();
  } else {
    const asset = assembly.children[0];
    const bounds = new THREE.Box3().setFromObject(asset, true);
    asset.position.sub(bounds.getCenter(new THREE.Vector3()));
    asset.position.y = -bounds.min.y;
    scene.updateMatrixWorld(true);
  }
  return scene;
}

function makeRig(model) {
  const { THREE, width, joints, bones, unit, assembly } = model;
  function joint(parent, name, x, y, z) {
    const bone = new THREE.Bone();
    bone.name = name;
    bone.position.set(x, y, z).multiplyScalar(unit).sub(parent.getWorldPosition(new THREE.Vector3()));
    parent.add(bone);
    joints.set(name, bones.length);
    bones.push(bone);
    return bone;
  }
  const hips = joint(assembly, "Hips", 0, 934, -5);
  const spine = joint(hips, "Spine", 0, 1080, -8);
  const chest = joint(spine, "Chest", 0, 1270, -12);
  joint(joint(chest, "Neck", 0, 1494, 0), "Head", 0, 1578, 10);
  model.sides = [1, -1].map(sign => {
    const side = sign > 0 ? "Left" : "Right";
    const reach = 197 * width;
    const shoulder = joint(chest, side + "Shoulder", sign * 76 * width, 1464, -5);
    const upper = joint(shoulder, side + "UpperArm", sign * reach, 1448, 0);
    const elbow = joint(upper, side + "LowerArm", sign * (reach + 310), 1436, -20);
    const hand = joint(elbow, side + "Hand", sign * (reach + 572), 1422, 7);
    const thigh = joint(hips, side + "UpperLeg", sign * 96 * width, 934, -5);
    const knee = joint(thigh, side + "LowerLeg", sign * 116 * width, 510, 23);
    const ankle = joint(knee, side + "Foot", sign * 134 * width, 114, -3);
    joint(ankle, side + "Toes", sign * 142 * width, 48, 126);
    const fingers = ["Index", "Middle", "Ring", "Little", "Thumb"].map((digit, i) => {
      const length = [82, 91, 84, 66, 66][i], thumb = i === 4;
      const path = t => thumb ? [sign * (reach + 611 + 55 * t), 1417 - 23 * t, 39 + 53 * t - 14 * t * t]
        : [sign * (reach + 664 - 2 * i + length * t), 1416 - 4 * t - 21 * t * t, 42 - i * 23 + (2 - i) * t * 4];
      const name = side + digit;
      const base = joint(hand, name + "Proximal", ...path(0));
      const mid = joint(base, name + "Intermediate", ...path(0.45));
      joint(mid, name + "Distal", ...path(0.76));
      return { name, path, i };
    });
    return { sign, side, reach, fingers };
  });
}

function blendJoint(a, b, t) {
  if (t <= 0.058) return a;
  if (t >= 0.942) return b;
  return [a, b, t * t * (3 - 2 * t)];
}

function expeditionPalette(THREE, spec, detailed) {
  const size = detailed ? 128 : 16;
  function texture(data, colorSpace) {
    const map = new THREE.DataTexture(data, size, size);
    map.colorSpace = colorSpace;
    map.wrapS = map.wrapT = THREE.RepeatWrapping;
    map.repeat.setScalar(detailed ? 3 : 1);
    map.magFilter = THREE.LinearFilter;
    map.minFilter = THREE.LinearMipmapLinearFilter;
    map.generateMipmaps = true;
    map.needsUpdate = true;
    return map;
  }
  function finish(name, color, roughness, metalness, relief, pattern) {
    const heights = new Float32Array(size * size);
    let seed = spec.seed ^ (name.length << 12);
    for (let i = 0; i < heights.length; i++) {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
      const x = i % size, y = Math.floor(i / size);
      const weft = ((x >> 2) + (y >> 2)) % 2 ? x : y;
      const thread = (1 + Math.sin((weft + 0.5) * Math.PI / 2)) * 0.22;
      const rib = x % 32 < 2 || y % 32 < 2 ? 0.2 : 0;
      const brushed = (1 + Math.sin((x + y) * Math.PI / 4)) * 0.16;
      const grain = seed / 4294967296;
      heights[i] = pattern === "weave" ? thread + rib + 0.3 * grain
        : pattern === "brushed" ? brushed + 0.4 * grain : grain * 0.64;
    }
    const tint = new Uint8Array(heights.length * 4), orm = new Uint8Array(tint.length), normal = new Uint8Array(tint.length);
    const sample = (x, y) => heights[((y + size) % size) * size + (x + size) % size];
    for (let i = 0; i < heights.length; i++) {
      const x = i % size, y = Math.floor(i / size), grain = heights[i] * (detailed ? 1 : 0.25);
      const v = 255 - grain * (pattern === "weave" ? 41 : 22);
      tint.set([v, v, v, 255], 4 * i);
      orm.set([255, 251 - 48 * grain, 255 - metalness * 23 * grain, 255], 4 * i);
      const dx = sample(x - 1, y) - sample(x + 1, y), dy = sample(x, y - 1) - sample(x, y + 1);
      const scale = 127 / Math.hypot(dx, dy, 1);
      normal.set([128 + dx * scale, 128 + dy * scale, 128 + scale, 255], 4 * i);
    }
    const packed = texture(orm, THREE.NoColorSpace);
    return new THREE.MeshStandardMaterial({
      name, color, metalness, roughness, map: texture(tint, THREE.SRGBColorSpace),
      roughnessMap: packed, metalnessMap: packed, normalMap: texture(normal, THREE.NoColorSpace),
      normalScale: new THREE.Vector2().setScalar(detailed ? relief : 0.025),
    });
  }
  return {
    shell: finish("Ripstop", spec.primary, 0.7, 0, 0.28, "weave"),
    trim: finish("Signal tape", spec.accent, 0.51, 0.05, 0.14, "weave"),
    ink: finish("Obsidian", "#211d29", 0.54, 0, 0.09),
    twill: finish("Storm twill", "#314058", 0.87, 0, 0.36, "weave"),
    ivory: finish("Porcelain", "#fff2ce", 0.44, 0.03, 0.09),
    brass: finish("Satin brass", "#eeb974", 0.36, 0.7, 0.16, "brushed"),
    leather: finish("Waxed hide", "#813f32", 0.68, 0, 0.22),
    skin: finish("Complexion", spec.style === "pilot" ? "#a95b3c" : "#da8a60", 0.65, 0, 0.08),
  };
}

function component(model, name, binding, parent = model.assembly) {
  const { THREE, character, palette, detailed, joints, unit } = model;
  const pieces = new Map();
  const vector = (x, y, z) => new THREE.Vector3(x, y, z);
  function sweep(fabric, rows, exponent = 1, resolution = 16, orient, warp) {
    const n = detailed ? resolution : Math.max(6, Math.ceil(resolution / 2));
    const rings = rows.map(row => vector(...row));
    const piece = { positions: [], uv: [], faces: [], ids: [], weights: [], seams: [] };
    if (!pieces.has(fabric)) pieces.set(fabric, []);
    pieces.get(fabric).push(piece);
    function vertex(p, u, v) {
      piece.positions.push(p.x * unit, p.y * unit, p.z * unit);
      piece.uv.push(u, v);
      if (character) {
        const bind = typeof binding === "string" ? binding : binding(p.x, p.y, p.z);
        const [a, b, t] = typeof bind === "string" ? [bind, bind, 0] : bind;
        if (!joints.has(a) || !joints.has(b)) throw new Error("Unknown joint for " + name);
        piece.ids.push(joints.get(a), joints.get(b), 0, 0);
        piece.weights.push(1 - t, t, 0, 0);
      }
    }
    let axis = vector(...(orient || [1, 0, 0]));
    const profile = x => Math.sign(x) * Math.pow(Math.abs(x) < 1e-8 ? 0 : Math.abs(x), exponent);
    const lengths = [0], loops = [];
    for (let i = 0; i < rows.length; i++) {
      const tangent = orient ? rings[Math.min(i + 1, rows.length - 1)].clone()
        .sub(rings[Math.max(0, i - 1)]).normalize() : vector(0, 1, 0);
      axis.addScaledVector(tangent, -axis.dot(tangent)).normalize();
      const depth = axis.clone().cross(tangent);
      const loop = [];
      for (let j = 0; j < n; j++) {
        const angle = 2 * Math.PI * j / n;
        const u = -profile(Math.sin(angle)), v = -profile(Math.cos(angle));
        const p = rings[i].clone().addScaledVector(axis, u * rows[i][3]).addScaledVector(depth, v * rows[i][4]);
        if (warp) warp(p, u, v, i);
        loop.push({ p, u, v });
      }
      if (i) lengths.push(lengths[i - 1] + loop.reduce((sum, a, j) => sum + a.p.distanceTo(loops[i - 1][j].p), 0));
      loops.push(loop);
    }
    const arcs = loops.map(loop => {
      const arc = [0];
      for (let j = 0; j < n; j++) arc.push(arc[j] + loop[j].p.distanceTo(loop[(j + 1) % n].p));
      return arc;
    });
    const circumference = arcs.reduce((total, arc) => total + arc[n], 0) / arcs.length;
    const span = lengths.at(-1) / n;
    const scale = Math.min(1 / circumference, 0.68 / span);
    for (const [i, loop] of loops.entries()) {
      const arc = arcs[i];
      const first = piece.uv.length / 2;
      piece.seams.push([first, first + n]);
      for (let j = 0; j <= n; j++) {
        vertex(loop[j % n].p, scale * circumference * arc[j] / arc[n], scale * lengths[i] / n);
        if (i && j < n) {
          const b = first + j, a = b - n - 1;
          piece.faces.push(a, a + 1, b, b, a + 1, b + 1);
        }
      }
    }
    for (const end of [0, 1]) {
      const loop = end ? loops.at(-1) : loops[0], center = piece.uv.length / 2;
      const x = end ? 0.75 : 0.25;
      vertex(loop.reduce((p, a) => p.add(a.p), vector(0, 0, 0)).divideScalar(n), x, 0.845);
      const [, , , a, b] = end ? rows.at(-1) : rows[0];
      const capScale = Math.min(0.24 / a, 0.15 / b);
      for (const { p, u, v } of loop) vertex(p, x + u * a * capScale, 0.845 + (end ? -v : v) * b * capScale);
      for (let j = 0; j < n; j++) {
        const a = center + 1 + j, b = center + 1 + (j + 1) % n;
        if (end) piece.faces.push(center, a, b);
        else piece.faces.push(center, b, a);
      }
    }
  }
  function bead(fabric, x, y, z, rx, ry, rz, exponent = 1, warp) {
    const rings = detailed ? 7 : 4;
    const rows = Array.from({ length: rings }, (_, i) => {
      const angle = (i / (rings - 1) - 0.5) * 2.88, r = Math.cos(angle) ** exponent;
      return [x, y + ry * Math.sin(angle), z, rx * r, rz * r];
    });
    sweep(fabric, rows, exponent, 12, null, warp);
  }
  function cord(fabric, path, radius, up, depth = radius) {
    sweep(fabric, path.map(p => [...p, radius, depth]), 1, 8, up);
  }
  model.components.push(() => {
    for (const [fabric, parts] of pieces) {
      const geometry = new THREE.BufferGeometry();
      const positions = [], uv = [], ids = [], weights = [], faces = [], seams = [];
      const grid = Math.ceil(Math.sqrt(parts.length));
      for (const [i, p] of parts.entries()) {
        const offset = positions.length / 3;
        positions.push(...p.positions);
        ids.push(...p.ids);
        weights.push(...p.weights);
        faces.push(...p.faces.map(index => index + offset));
        for (const [a, b] of p.seams) seams.push([a + offset, b + offset]);
        for (let j = 0; j < p.uv.length; j += 2) {
          uv.push((i % grid + 0.01 + p.uv[j] * 0.98) / grid,
            (Math.floor(i / grid) + 0.01 + p.uv[j + 1] * 0.98) / grid);
        }
      }
      geometry.setIndex(faces);
      geometry.setAttribute("position", new THREE.Float32BufferAttribute(positions, 3));
      geometry.setAttribute("uv", new THREE.Float32BufferAttribute(uv, 2));
      geometry.computeVertexNormals();
      const normal = geometry.attributes.normal;
      for (const [a, b] of seams) {
        const mean = vector().fromBufferAttribute(normal, a).add(vector().fromBufferAttribute(normal, b)).normalize();
        for (const index of [a, b]) normal.setXYZ(index, mean.x, mean.y, mean.z);
      }
      if (character) {
        geometry.setAttribute("skinIndex", new THREE.Uint16BufferAttribute(ids, 4));
        geometry.setAttribute("skinWeight", new THREE.Float32BufferAttribute(weights, 4));
      }
      const Mesh = character ? THREE.SkinnedMesh : THREE.Mesh;
      const mesh = new Mesh(geometry, palette[fabric]);
      mesh.name = name + "_" + fabric;
      parent.add(mesh);
    }
  });
  return { sweep, bead, cord };
}

function sculptLimbs(model, { sign, side, reach }) {
  const { width, depth, detailed, pilot } = model;
  const sleeve = component(model, side + "Sleeve", x => {
    const s = sign * x - reach;
    if (s < 56) return blendJoint(side + "Shoulder", side + "UpperArm", (s + 66) / 122);
    if (s > 510) return blendJoint(side + "LowerArm", side + "Hand", (s - 542) / 60);
    return blendJoint(side + "UpperArm", side + "LowerArm", (s - 240) / 140);
  });
  const elbow = [
    [-64, 48, 59], [-30, 73, 78], [5, 81, 82], [42, 79, 77], [87, 68, 70],
    [135, 67, 66], [188, 64, 60], [228, 59, 57], [253, 56, 55], [277, 51, 53],
    [294, 53, 55], [310, 56, 56], [326, 54, 55], [344, 52, 54], [372, 56, 56],
    [405, 59, 57], [439, 55, 53], [482, 48, 48], [512, 46, 44], [525, 50, 48],
    [539, 45, 44], [557, 39, 38], [573, 33, 34],
  ];
  const fold = (p, u, v, ring) => {
    const pinch = Math.sin(0.091 * p.x + v * 3 + 1.3 * u + side.length);
    if (detailed && ring > 3) p.y += 3.2 * u * pinch;
    if (ring > 7 && ring < 15) p.z += 5 * (v - 0.8) * Math.cos((ring - 11) * 1.4);
  };
  sleeve.sweep("shell", elbow.map(([x, a, b]) =>
    [sign * (reach + x), 1448 - x * 0.043, x < 310 ? -x * 0.065 : -20 + (x - 310) * 0.103, a * depth, b * depth]),
    pilot ? 0.86 : 0.96, 16, [0, 1, 0], fold);
  const trousers = component(model, side + "Trouser", (x, y, z) => {
    if (y > 770) return blendJoint(side + "UpperLeg", "Hips", (y - 838 + 0.2 * z) / 164);
    if (y < 220) return blendJoint(side + "Foot", side + "LowerLeg", (y - 92) / 84);
    return blendJoint(side + "LowerLeg", side + "UpperLeg", (y - 410) / 200);
  });
  const knee = [
    [139, 51, 52, -2], [185, 59, 65, -4], [224, 60, 69, -5], [244, 65, 66, -6],
    [266, 62, 72, -9], [320, 69, 81, -11], [370, 72, 83, -8], [408, 69, 77, 1],
    [438, 64, 71, 12], [468, 64, 70, 17], [490, 66, 73, 20], [510, 68, 75, 23],
    [530, 70, 74, 23], [551, 69, 75, 21], [580, 75, 83, 18], [615, 76, 87, 16],
    [667, 82, 95, 9], [733, 90, 99, 3], [810, 94, 108, 0], [874, 97, 112, -6],
    [925, 95, 110, -9], [978, 84, 98, -4], [1005, 75, 90, -1],
  ];
  trousers.sweep("twill", knee.map(([y, a, b, z]) =>
    [sign * (139 - 0.045 * y) * width, y, z, a * width, b * depth]), 0.88, 20, null,
    (p, u, v, i) => {
      if (detailed) p.y += 5 * Math.sin(4 * u + 2 * v + i * 1.7) * Math.abs(i - 11) / 11;
    });
}

function sculptGlove(model, { sign, side, reach, fingers }) {
  const { sweep, cord } = component(model, side + "Palm", side + "Hand");
  const up = [0, 1, 0];
  const palm = [[555, 31, 30], [577, 31, 33], [600, 29, 41], [627, 27, 49], [654, 22, 47], [669, 13, 40]];
  sweep("leather", palm.map(([x, a, b]) => [sign * (x + reach), 1432 - 0.12 * (x - 540), 7, a, b]), 0.78, 12, up);
  if (model.detailed) {
    cord("ink", [-29, -11, 11, 30, 45].map(z =>
      [sign * (reach + 644 - z * z * 0.003), 1446 - (z - 7) ** 2 * 0.006, z]), 4, up);
  }
  for (const { name, path, i } of fingers) {
    const digit = component(model, name + "Glove", x => {
      const t = (x - path(0)[0]) / (path(1)[0] - path(0)[0]);
      if (t < 0.2) return blendJoint(side + "Hand", name + "Proximal", (t + 0.12) / 0.32);
      if (t < 0.6) return blendJoint(name + "Proximal", name + "Intermediate", (t - 0.31) / 0.28);
      return blendJoint(name + "Intermediate", name + "Distal", (t - 0.63) / 0.26);
    });
    const contour = [[-0.16, 10], [0.08, 12], [0.32, 10], [0.45, 11], [0.57, 10], [0.76, 9.8], [0.91, 9], [1, 4]];
    const scale = [1, 1, 0.95, 0.86, 1.23][i];
    digit.sweep("leather", contour.map(([t, r]) => [...path(t), r * scale * 1.14, r * scale]), 0.86, 8, up);
  }
}

function sculptHead(model) {
  const { depth, detailed, pilot, spec } = model;
  const w = 1 + (depth - 1) * 0.76;
  const { sweep, cord, bead } = component(model, "Portrait", "Head");
  const jaw = pilot ? 1.12 : 1;
  const skull = [
    [1549, 22, 25, 60], [1555, 37, 41, 52], [1572, 56 * jaw, 61, 33],
    [1595, 72 * jaw, 80, 20], [1616, 82, 94, 10], [1636, 90, 102, 6], [1654, 91, 101, 5],
    [1670, 90, 104, 4], [1686, 90, 108, 3], [1716, 90, 106, 0], [1740, 84, 92, -5],
    [1764, 64, 72, -4], [1778, 34, 40, -5],
  ];
  sweep("skin", skull.map(([y, x, z, offset]) => [0, y, offset, x * w, z]), 0.83, 32, null,
    (p, u, v) => {
      const cheek = Math.exp(-(((Math.abs(u) - 0.49) * 4) ** 2));
      if (v > 0) p.z += cheek * (4 * Math.exp(-(((p.y - 1632) / 13) ** 2)) - 8 * Math.exp(-(((p.y - 1659) / 14) ** 2)));
    });
  sweep("skin", [[0, 1617, 107, 6, 7], [0, 1623, 112, 14, 13], [0, 1630, 115, 12, 16],
    [0, 1640, 108, 10, 15], [0, 1667, 103, 8, 8], [0, 1680, 105, 6, 6]], 0.92, 16);
  const up = [0, 1, 0], forward = [0, 0, 1];
  for (const sign of [-1, 1]) {
    const eye = sign * 36 * w;
    const tilt = (p, u) => {
      p.z -= sign * u * 6;
      p.y += 2.2 * sign * u;
    };
    bead("skin", sign * 90 * w, 1632, 0, 16, 28, 17);
    bead("ivory", eye, 1655, 98, 21, 10, 9, 1, tilt);
    bead("ink", eye, 1656, 106, 8.5, 9, 4);
    const line = [[-20, 1653, 103], [-11, 1662, 107], [0, 1665, 104], [13, 1663, 99], [22, 1658, 91]];
    cord("ink", line.map(([x, y, z]) => [eye + sign * x, y, z]), 2.5, up);
    const brow = [[-21, 1676, 108, 2], [-12, 1678, 107, 5], [7, 1683, 101, 5], [20, 1680, 93, 4], [28, 1674, 83, 1.4]];
    sweep("ink", brow.map(([x, y, z, r]) => [eye + sign * x, y + (sign > 0 ? 2 : 0), z, r, 3]), 0.8, 8, up);
    if (detailed) {
      bead("ivory", eye - 2.6, 1659, 109, 2.6, 2.5, 1.9);
      bead("leather", sign * 8, 1622, 121, 3.3, 1.8, 2.1);
      bead("leather", sign * 101 * w, 1635, 6, 6, 14, 8);
      bead("brass", sign * 97 * w, 1611, 9, 5, 6, 5);
    }
  }
  const smile = [[-27, 1599, 95], [-14, 1595, 99], [0, 1596, 101], [15, 1596, 99], [26, 1600, 95]];
  cord("leather", smile, 2.6, up, 2.9);
  if (detailed) bead("skin", 0, 1590, 97, 16, 4, 5);
  const cap = spec.accessory === "hat";
  const hair = [[0, 1576, -52, 38, 29], [0, 1608, -50, 73, 50], [0, 1650, -49, 91, 61],
    [0, 1697, -32, 98, 87], [0, 1731, -9, 99, 112], [4, 1766, -7, 82, 93],
    [9, 1791, -5, 50, 58], [12, 1800, 1, 20, 22]];
  sweep("ink", hair.map(([x, y, z, a, b]) => [x, y, z, a * w, b]), 0.94, 24);
  if (cap) return;
  const locks = [
    [[62, 1726, 52, 9], [22, 1761, 74, 22], [-30, 1752, 89, 21], [-75, 1711, 63, 14], [-85, 1675, 38, 3]],
    [[65, 1717, 59, 13], [36, 1744, 89, 24], [-11, 1737, 101, 21], [-63, 1704, 84, 12], [-79, 1661, 59, 2]],
    [[76, 1705, 59, 8], [51, 1721, 91, 18], [10, 1710, 108, 16], [-34, 1691, 102, 9], [-55, 1666, 89, 2]],
  ];
  for (const lock of locks) {
    sweep("ink", lock.map(([x, y, z, r]) => [x * w, y, z, r * 0.8, r]), 1, 12, forward);
  }
  if (detailed) cord("leather", [[61 * w, 1730, 98], [39 * w, 1739, 108],
    [-10 * w, 1727, 117], [-48 * w, 1702, 101]], 3.6, forward);
}
