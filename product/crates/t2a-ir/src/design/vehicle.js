function buildAsset(THREE, spec, detailed) {
  const scene = new THREE.Scene();
  const assembly = new THREE.Group();
  assembly.name = "T2A_Assembly";
  scene.add(assembly);
  const tau = 2 * Math.PI;
  const samples = (count, fn) => Array.from({ length: count + 1 }, (_, i) => fn(i / count, i));
  const mix = (a, b, t) => a + (b - a) * t;
  const bell = x => Math.exp(-x * x);

  function finish(name, color, metalness, roughness, grain, emissive = 0) {
    const n = detailed ? 64 : 8;
    const albedo = new Uint8Array(n * n * 4), gloss = new Uint8Array(albedo.length);
    let state = spec.seed ^ name.length;
    for (let i = 0; i < n * n; i++) {
      state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
      const x = i % n, y = Math.floor(i / n);
      const weave = Math.sin((x + y) * tau / 8) * Math.cos((x - y) * tau / 4);
      const cut = grain === "braid" ? 0.45 + 0.38 * weave : grain === "turned" ? (y % 4) / 5 : 0;
      const noise = (state / 4294967296 + cut) * (detailed ? 1 : 0.2);
      const level = 255 - noise * (grain === "braid" ? 42 : grain === "grain" ? 27 : 12);
      albedo.set([level, level, level, 255], 4 * i);
      gloss.set([255, 255 - noise * 52, 255, 255], 4 * i);
    }
    function texture(bytes, space) {
      const map = new THREE.DataTexture(bytes, n, n);
      map.colorSpace = space;
      map.wrapS = map.wrapT = THREE.RepeatWrapping;
      map.repeat.setScalar(detailed ? 4 : 1);
      map.magFilter = THREE.LinearFilter;
      map.minFilter = THREE.LinearMipmapLinearFilter;
      map.generateMipmaps = map.needsUpdate = true;
      return map;
    }
    return new THREE.MeshStandardMaterial({
      name, color, roughness, metalness, emissive,
      map: texture(albedo, THREE.SRGBColorSpace),
      roughnessMap: texture(gloss, THREE.NoColorSpace),
    });
  }
  const paint = finish("Pearl", spec.primary, 0.48, detailed ? 0.24 : 0.43, "flake");
  const graphite = finish("Carbon", 0x18202c, 0.28, 0.46, "braid");
  const rubber = finish("Compound", 0x2b2d31, 0.02, 0.88, "grain");
  const alloy = finish("Forged", 0xc4d1db, 0.81, 0.29, "turned");
  const glass = finish("Smoke", 0x173349, 0.32, 0.14, "tint");
  Object.assign(glass, { transparent: true, opacity: detailed ? 0.71 : 0.94, depthWrite: false });
  const accent = finish("Inlay", spec.accent, 0.36, 0.32, "flake");
  const ice = finish("Arc", 0xeaffff, 0.15, 0.19, "turned", 0x9aeaff);
  const stop = finish("Ruby", 0xff1738, 0.25, 0.21, "turned", 0xe30918);

  function mesh(name, material, geometry, parent = assembly) {
    const obj = new THREE.Mesh(geometry, material);
    obj.name = name;
    parent.add(obj);
    return obj;
  }

  function surface(name, mat, rows, flip = false, parent = assembly, copies = 1, backing = null) {
    const pos = [], uv = [], indices = [];
    function patch(grid, i, tile = 0, reverse = false) {
      const cols = grid[0].length;
      const distances = points => {
        let length = 0;
        return points.map((p, j) => {
          if (j) length += Math.hypot(...p.map((x, k) => x - points[j - 1][k]));
          return length;
        });
      };
      const u = distances(grid[Math.floor(grid.length / 2)]);
      const v = distances(grid.map(row => row[Math.floor(cols / 2)]));
      const extent = Math.max(copies * u[cols - 1], v[grid.length - 1]);
      grid.forEach((row, j) => row.forEach((p, k) => {
        const d = pos.length / 3, b = d - cols, a = b - 1, c = d - 1;
        pos.push(...p);
        const x = (i * u[cols - 1] + u[k]) / extent, y = v[j] / extent;
        if (backing) uv.push((x + tile % 3) / 3, (y + Math.floor(tile / 3)) / 2);
        else uv.push(x, y);
        if (j && k) {
          if (flip !== reverse) indices.push(a, c, b, b, c, d);
          else indices.push(a, b, c, b, d, c);
        }
      }));
    }
    for (let i = 0; i < copies; i++) {
      const front = typeof rows === "function" ? rows(i) : rows;
      patch(front, i);
      if (!backing) continue;
      const back = front.map(row => row.map(p => p.map((x, axis) => x + backing[axis])));
      patch(back, i, 1, true);
      const border = grid => [grid.map(row => row[0]), grid[grid.length - 1],
        grid.map(row => row[row.length - 1]).reverse(), grid[0].slice().reverse()];
      const inner = border(back);
      border(front).forEach((edge, j) => patch([edge, inner[j]], i, 2 + j));
    }
    const geo = new THREE.BufferGeometry();
    geo.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
    geo.setAttribute("uv", new THREE.Float32BufferAttribute(uv, 2));
    geo.setIndex(indices);
    geo.computeVertexNormals();
    return mesh(name, mat, geo, parent);
  }

  function bead(name, mat, points, r) {
    const path = new THREE.CatmullRomCurve3(points.map(p => new THREE.Vector3(...p)));
    mesh(name, mat, new THREE.TubeGeometry(path, points.length * 2, r, 6));
  }

  const axle = 1.33, radius = 0.355, arch = 0.393;
  const archSteps = detailed ? 24 : 10;
  const opening = z => samples(archSteps, t => z - arch * Math.cos(t * Math.PI));
  const stations = [-2.22, -2.16, -2.05, -1.93, -1.815, -1.756, ...opening(-axle),
    -0.904, ...samples(detailed ? 16 : 6, t => mix(-0.84, 0.84, t)), 0.904,
    ...opening(axle), 1.756, 1.815, 1.93, 2.05, 2.16, 2.22];
  const ribs = [0, 0.31, 0.45, 0.5, 0.56, 0.66, 0.76, 0.84, 0.91, 0.962, 0.99, 1];
  const span = ribs.slice(1).reverse().map(a => -a).concat(ribs);
  const inset = z => Math.max(0, (Math.abs(z) - 1.76) / 0.46);
  const wrap = (x, y, z) => [x, y, z - Math.sign(z) * 0.28 * inset(z) * Math.abs(x) ** 3];
  function section(z) {
    const front = bell((z + axle) / 0.59), rear = bell((z - axle) / 0.68);
    const slope = (Math.max(0, -z) / 2.22) ** 2;
    const width = 0.933 + 0.066 * front + 0.079 * rear - 0.065 * inset(z) ** 2;
    const shoulder = 0.771 - 0.265 * slope + 0.18 * front + 0.132 * rear;
    const deck = 0.731 - 0.235 * slope + 0.045 * Math.max(0, z) / 2.22;
    const dz = Math.abs(Math.abs(z) - axle);
    const hem = dz <= arch + 1e-8 ? radius + Math.sqrt(Math.max(0, arch ** 2 - dz ** 2)) : 0.155;
    return { width, shoulder, deck, hem, flare: bell(dz / 0.51) };
  }
  function crown(z, fraction, lift = 0) {
    const { width, shoulder, deck } = section(z);
    const a = Math.abs(fraction), t = Math.min(1, Math.max(0, (a - 0.46) / 0.38));
    const y = mix(deck - 0.077 * a * a, shoulder, t * t * (3 - 2 * t));
    return wrap(width * fraction, y + lift - 0.061 * (Math.max(0, a - 0.84) / 0.16) ** 2, z);
  }
  function flank(z, t, s, lift = 0) {
    const { width, shoulder, hem, flare } = section(z);
    const tuck = (1 - flare) * (0.049 * t + 0.044 * Math.sin(Math.PI * t) ** 2);
    return wrap(s * (width - tuck + lift), mix(shoulder - 0.061, hem, t), z);
  }
  surface("Coachwork", paint, stations.map(z => span.map(a => crown(z, a))), true);
  const levels = [0, 0.12, 0.18, 0.37, 0.6, 0.85, 0.95, 1];
  const sides = [-1, 1];
  const liner = (z, a) => wrap(a * 0.642, section(z).hem - 0.013, z);
  const pan = (z, a) => wrap(a * 0.637, 0.128, z);
  for (const s of sides) {
    const tag = s < 0 ? "L" : "R";
    surface("Haunch_" + tag, paint, stations.map(z => levels.map(t => flank(z, t, s))), s > 0);
    surface("Wheelhouse_" + tag, graphite, stations.map(z =>
      [flank(z, 1, s), liner(z, s), pan(z, s)]), s > 0);
  }
  surface("Belly", graphite, stations.map(z => span.map(a => pan(z, a))));

  function fascia(name, mat, end, courses, depth, seat = -0.008) {
    const spanX = courses[0][1] - courses[0][0];
    const segments = Math.max(2, Math.ceil(Math.abs(spanX) * 15));
    surface(name, mat, courses.map(([left, right, y, tilt = 0]) => samples(segments, t => {
      const p = wrap(mix(left, right, t), y + t * tilt, end * 2.22);
      p[2] += end * depth;
      return p;
    })), end * spanX > 0, assembly, 1, [0, 0, end * (seat - depth)]);
  }
  for (const end of sides) {
    const z = end * 2.22;
    const cap = levels.map(t => span.map(a => {
      const [w, edge] = flank(z, t, 1);
      return wrap(a * w, edge + (1 - t) * (crown(z, a)[1] - crown(z, 1)[1]), z);
    }));
    cap.push(span.map(a => liner(z, a)), span.map(a => pan(z, a)));
    surface(end < 0 ? "Nose" : "Transom", paint, cap, end > 0);
    surface(end < 0 ? "Splitter" : "Diffuser", graphite, [
      [0.86, 0.163, -0.08], [0.89, 0.164, 0.04], [0.89, 0.155, 0.061],
      [0.89, 0.133, 0.062], [0.881, 0.123, 0.042], [0.74, 0.11, -0.26],
    ].map(([w, y, offset]) => span.map(a => {
      const p = wrap(a * w, y + 0.036 * a ** 4, z);
      p[2] += end * offset;
      return p;
    })), end > 0);
  }
  fascia("Mouth", graphite, -1, [[-0.34, 0.34, 0.385], [-0.487, 0.487, 0.184]], 0.009);
  fascia("TailCove", graphite, 1, [[-0.856, 0.856, 0.672], [-0.796, 0.796, 0.52]], 0.009);
  fascia("LightBridge", stop, 1, [[-0.826, 0.826, 0.636], [-0.82, 0.82, 0.614]], 0.019, 0.004);
  fascia("Venturi", graphite, 1, [[-0.743, 0.743, 0.379], [-0.814, 0.814, 0.152]], 0.012);
  if (detailed) {
    for (let i = -2; i <= 2; i++) {
      mesh("Strake_" + (i + 2), graphite, new THREE.BoxGeometry(0.023, 0.169, 0.24))
        .position.set(0.16 * i, 0.192, 2.158 - 0.009 * i * i);
    }
    for (let i = 0; i < 4; i++) {
      const w = 0.442 - i * 0.033, y = 0.227 + 0.041 * i;
      fascia("Grille_" + i, rubber, -1, [[-w, w, y], [-w, w, y - 0.014]], 0.02, 0.004);
    }
    surface("Ducktail", paint, [[2.065, 0], [2.19, 0.037], [2.24, 0.043], [2.232, -0.011]]
      .map(([z, lift]) => samples(28, t => crown(z, 1.82 * t - 0.91, lift))), true);
    surface("DeckLouvers", graphite, i => {
      const z = 1.539 + i * 0.096;
      return [[0, 0.003], [0.019, 0.022], [0.064, 0.009]].map(([dz, h]) =>
        samples(16, t => crown(z + dz - 0.068 * Math.sin(t * Math.PI), (2 * t - 1) * (0.42 + i * 0.015), h)));
    }, true, assembly, 5, [0, -0.03, 0]);
    fascia("NoseInlay", accent, -1, [[-0.044, 0.044, 0.456], [-0.012, 0.012, 0.415]], 0.007);
    fascia("TailInlay", accent, 1, [[-0.059, 0.059, 0.595], [-0.012, 0.012, 0.543]], 0.017, 0.003);
  }
  for (const s of sides) {
    const tag = s < 0 ? "L" : "R";
    fascia("Duct_" + tag, graphite, -1, [[s * 0.446, s * 0.827, 0.393, 0.047], [s * 0.547, s * 0.776, 0.211]], 0.011);
    function blade(name, mat, rows, h, seat = -0.009) {
      surface(name + "_" + tag, mat, rows.map(([z, a, b]) =>
        samples(12, t => crown(z, s * mix(a, b, t), h))), s > 0, assembly, 1, [0, seat - h, 0]);
    }
    blade("LampWell", graphite, [[-2.212, 0.446, 0.778], [-2.124, 0.534, 0.93], [-1.846, 0.845, 0.93]], 0.009);
    blade("Daylight", ice, [[-2.194, 0.474, 0.789], [-2.159, 0.521, 0.84]], 0.017, 0.002);
    if (!detailed) continue;
    blade("Saber", ice, [[-2.166, 0.825, 0.857], [-2.103, 0.878, 0.911], [-1.859, 0.889, 0.904]], 0.019, 0.003);
    blade("Return", ice, [[-2.097, 0.625, 0.823], [-2.065, 0.658, 0.834]], 0.018, 0.004);
    blade("HoodVent", graphite, [[-1.706, 0.315, 0.451], [-1.569, 0.327, 0.452], [-1.35, 0.454, 0.481]], 0.006);
    const outlet = [[0.124, -0.029], [0.123, 0.031], [0.121, 0.039],
      [0.11, 0.041], [0.107, 0.035], [0.106, 0.007]];
    surface("Outlet_" + tag, alloy, outlet.map(([w, depth]) => samples(24, t => {
      const p = wrap(0.545 * s + w * Math.cos(t * tau), 0.286 + w * 0.542 * Math.sin(t * tau), 2.22);
      p[2] += depth;
      return p;
    })));
    for (let i = 0; i < 3; i++) {
      const x = s * (0.489 + i * 0.103);
      fascia("FinLight_" + tag + i, stop, 1, [[x, x + s * 0.04, 0.606], [x - s * 0.066, x - s * 0.043, 0.542]], 0.02, 0.004);
      const y = 0.261 + i * 0.056;
      fascia("Vane_" + tag + i, alloy, -1, [[s * (0.544 - i * 0.024), s * 0.773, y, 0.019],
        [s * (0.543 - i * 0.024), s * 0.771, y - 0.012, 0.019]], 0.022, 0.005);
    }
    surface("Sill_" + tag, graphite, [-0.919, -0.72, 0.38, 0.77, 0.92].map((z, i) =>
      [[0.8, 0.18], [0.943, i === 3 ? 0.235 : 0.19], [0.959, 0.133], [0.736, 0.121]].map(([x, y]) => [x * s, y, z])), s > 0);
    bead("Coachline_" + tag, accent, [[0.941 * s, 0.18, -0.873], [0.952 * s, 0.174, 0.19],
      [0.956 * s, 0.198, 0.675], [0.94 * s, 0.172, 0.896]], 0.009);
    const scoop = [[-0.185, 0.8, 0.834], [0.415, 0.54, 0.842], [0.692, 0.236, 0.77], [0.844, 0.166, 0.368]];
    surface("SideScoop_" + tag, graphite, scoop.map(([z, top, low]) =>
      samples(8, t => flank(z, mix(top, low, t), s, 0.012))), s > 0);
    bead("IntakeBrow_" + tag, paint, scoop.map(([z, top]) => flank(z, top, s, 0.013)), 0.019);
    bead("Pull_" + tag, alloy, [0.243, 0.324, 0.405].map(z => flank(z, 0.174, s, 0.004)), 0.012);
    bead("DoorGap_" + tag, graphite, [[-0.727, 0], [-0.702, 0.41], [-0.634, 0.799], [-0.416, 0.857],
      [0.12, 0.715], [0.427, 0.413], [0.553, 0]].map(([z, t]) => flank(z, t, s, 0.004)), 0.005);
  }

  const cabin = [
    [-1.106, 0.65, 0.69], [-0.928, 0.799, 0.68], [-0.678, 0.966, 0.645],
    [-0.421, 1.109, 0.609], [-0.235, 1.181, 0.577], [-0.081, 1.211, 0.565],
    [0.182, 1.224, 0.562], [0.468, 1.211, 0.55], [0.651, 1.17, 0.54],
    [0.883, 1.091, 0.515], [1.177, 0.942, 0.493], [1.535, 0.727, 0.453],
  ];
  function canopy([z, h, w], t) {
    return [w * t, h - 0.052 * t * t, z - 0.154 * z * t * t];
  }
  const panels = cabin.map(row => samples(detailed ? 20 : 8, t => canopy(row, t * 2 - 1)));
  surface("Windscreen", glass, panels.slice(0, 5), true);
  surface("Roof", paint, panels.slice(4, 9), true);
  surface("Backlight", glass, panels.slice(8), true);
  surface("Cockpit", graphite, stations.filter(z => z > -0.905 && z < 1.21)
    .map(z => samples(12, t => crown(z, (2 * t - 1) * (0.704 - 0.212 * z * z), 0.006))), true);
  for (const s of sides) {
    const tag = s < 0 ? "L" : "R";
    const lights = cabin.map(row => {
      const [x, y, z] = canopy(row, s);
      return samples(4, t => [mix(x, s * 0.823, t) + s * 0.016 * Math.sin(t * Math.PI),
        mix(y, Math.min(0.668, y - 0.05), t), z * (1 + 0.067 * t)]);
    });
    surface("QuarterGlass_" + tag, glass, lights.slice(0, 9), s > 0);
    surface("Buttress_" + tag, paint, lights.slice(8), s > 0);
    bead("Pillar_" + tag, paint, lights.map(row => row[0]), detailed ? 0.033 : 0.039);
    if (!detailed) continue;
    bead("WindowBar_" + tag, graphite, lights[7], 0.018);
    bead("MirrorArm_" + tag, graphite, [[s * 0.795, 0.756, -0.569], [s * 0.904, 0.816, -0.551],
      [s * 1.001, 0.856, -0.626]], 0.021);
    const pod = [[-0.737, 0.001], [-0.734, 0.029], [-0.707, 0.088], [-0.647, 0.133], [-0.583, 0.119]];
    surface("MirrorShell_" + tag, paint, pod.map(([z, w]) => samples(16, t =>
      [s * 1.002 + w * Math.cos(tau * t), 0.874 + w * 0.445 * Math.sin(tau * t), z])));
    mesh("MirrorLens_" + tag, alloy, new THREE.CylinderGeometry(0.118, 0.118, 0.019, 16)
      .rotateX(Math.PI / 2).scale(1, 0.433, 1)).position.set(s * 1.002, 0.874, -0.588);
    const bucket = [[0.664, 0.167], [0.881, 0.213], [0.943, 0.146], [1.073, 0.105], [1.1, 0.073], [1.106, 0.003]];
    surface("Bucket_" + tag, rubber, bucket.map(([h, w]) => samples(12, t =>
      [0.34 * s + w * Math.sin(tau * t), h, h * 0.29 + 0.047 + 0.092 * Math.cos(tau * t)])));
    bead("SeatPiping_" + tag, accent, bucket.map(([h, w]) =>
      [s * (0.34 + w * 0.834), h, h * 0.29 - 0.003]), 0.012);
  }
  if (detailed) {
    const hub = new THREE.Vector3(-0.335, 0.916, -0.236);
    const socket = new THREE.Vector3(hub.x, 0.765, -0.55);
    const rake = Math.atan2(hub.y - socket.y, hub.z - socket.z);
    mesh("Steering", rubber, new THREE.TorusGeometry(0.145, 0.02, 8, 28).rotateX(-rake)).position.copy(hub);
    mesh("Column", graphite, new THREE.CylinderGeometry(0.046, 0.062, hub.distanceTo(socket), 12)
      .rotateX(Math.PI / 2 - rake)).position.lerpVectors(socket, hub, 0.5);
    bead("Yoke", alloy, [-0.145, 0, 0.145].map(x => [hub.x + x, hub.y, hub.z]), 0.015);
    mesh("Dashboard", graphite, new THREE.BoxGeometry(1.286, 0.116, 0.205))
      .position.set(0, 0.741, -0.587);
  }

  function wheel(s, end) {
    const tag = (end < 0 ? "F" : "R") + (s < 0 ? "L" : "R");
    const group = new THREE.Group();
    group.name = "T2A_Part_Wheel_" + tag;
    group.position.set(0.832 * s, radius, axle * end);
    assembly.add(group);
    const width = end < 0 ? 1 : 1.074;
    const polar = (x, r, a) => [s * x * width, r * Math.cos(a), r * Math.sin(a)];
    function turn(name, mat, profile, steps, tread = false) {
      const part = surface(name + "_" + tag, mat, profile.map(([x, r]) => samples(steps, (t, i) => {
        const shoulder = tread ? Math.max(0, 1 - Math.abs(0.089 - Math.abs(x)) / 0.035) : 0;
        const groove = i % 3 === 1 ? 0.007 * shoulder : 0;
        return polar(x, r - groove, tau * t + shoulder * 0.079);
      })), s < 0, group);
      const normal = part.geometry.attributes.normal;
      for (let i = 0; i < normal.count; i += steps + 1) {
        const n = new THREE.Vector3().fromBufferAttribute(normal, i);
        n.add(new THREE.Vector3().fromBufferAttribute(normal, i + steps)).normalize();
        for (const j of [i, i + steps]) normal.setXYZ(j, n.x, n.y, n.z);
      }
    }
    const carcass = detailed
      ? [[0.12, 0.259], [0.132, 0.285], [0.133, 0.309], [0.126, 0.333],
        [0.106, 0.35], [0.087, 0.353], [0.067, radius], [0.06, 0.344], [0.052, radius]]
      : [[0.12, 0.259], [0.133, 0.318], [0.103, radius]];
    const tire = carcass.map(([x, r]) => [-x, r]).concat(carcass.slice().reverse());
    turn("Tire", rubber, tire, detailed ? 96 : 24, detailed);
    const steps = detailed ? 48 : 24;
    turn("Rim", alloy, [[-0.125, 0.259], [0.119, 0.26], [0.125, 0.254],
      [0.122, 0.245], [0.109, 0.24], [-0.125, 0.24], [-0.125, 0.259]], steps);
    function disk(name, mat, r, depth, x) {
      mesh(name + "_" + tag, mat, new THREE.CylinderGeometry(r, r, depth * width, steps)
        .rotateZ(Math.PI / 2), group).position.x = s * x * width;
    }
    disk("Brake", graphite, 0.228, 0.038, 0.032);
    disk("Hub", alloy, 0.061, 0.066, 0.08);
    disk("Lock", accent, 0.038, 0.017, 0.113);
    function spokes(name, profile) {
      surface(name + "_" + tag, alloy, i => profile.map(([r, x, offset, half]) =>
        [-1, -0.72, 0.72, 1].map(k => polar(x - (Math.abs(k) === 1 ? 0.013 : 0), r,
          i * tau / 5 + offset + half * k))), s > 0, group, 5);
    }
    spokes("Spoke", [[0.052, 0.102, 0, 0.457], [0.128, 0.094, 0.084, 0.139],
      [0.22, 0.117, 0.243, 0.062], [0.249, 0.12, 0.294, 0.082]]);
    if (!detailed) return;
    spokes("Fork", [[0.119, 0.093, 0.044, 0.081], [0.171, 0.11, -0.101, 0.071],
      [0.234, 0.111, -0.273, 0.046], [0.247, 0.119, -0.282, 0.063]]);
    turn("Pinstripe", accent, [[0.119, 0.256], [0.128, 0.256], [0.128, 0.25], [0.119, 0.25], [0.119, 0.256]], steps);
    turn("Rotor", rubber, [[0.045, 0.213], [0.056, 0.213], [0.056, 0.111], [0.045, 0.111], [0.045, 0.213]], steps);
    disk("Center", graphite, 0.021, 0.007, 0.123);
  }
  for (const end of sides) for (const s of sides) wheel(s, end);
  return scene;
}
