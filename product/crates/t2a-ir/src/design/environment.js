function buildAsset(THREE, spec, detailed) {
  const { PI, sin, cos, abs, floor, hypot, imul } = Math;
  const tau = 2 * PI, sides = [-1, 1], segments = detailed ? 32 : 12;
  const series = (count, make) => Array.from({ length: count }, (_, i) => make(i));
  function grain(x, y) {
    let h = imul(x, 374761393) ^ imul(y, 668265263) ^ imul(spec.seed, 1597334677);
    h = imul(h ^ (h >>> 13), 1274126177);
    return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
  }
  function noise(u, v, cols, rows = cols) {
    const x = floor(u * cols), y = floor(v * rows), a = u * cols - x, b = v * rows - y;
    const row = j => grain(x, j) * (1 - a) + grain((x + 1) % cols, j) * a;
    return row(y) * (1 - b) + row((y + 1) % rows) * b;
  }
  const rgb = hex => new THREE.Color(hex).convertLinearToSRGB().toArray();
  const stripe = rgb(spec.accent);
  function finish(name, tint, roughness, metalness) {
    const slab = name === "GraniteAggregate", brick = name === "Limewash";
    const size = detailed ? (slab ? 512 : 128) : 32, count = size * size;
    const base = rgb(tint), albedo = new Uint8ClampedArray(4 * count), orm = new Uint8ClampedArray(4 * count);
    const relief = new Float32Array(count), normal = new Uint8ClampedArray(4 * count);
    for (let i = 0; i < count; i++) {
      const x = i % size, y = floor(i / size), u = (x + .5) / size, v = (y + .5) / size;
      const grit = grain(x, y), stain = noise(u, v, 5), pitting = noise(u, v, 23);
      const streak = noise(u, v, 47, 3);
      let shade = .8 + .32 * stain, wear = 0, color = base, gloss = 0, height = .5;
      if (detailed) {
        shade += .18 * (grit - .5) + .24 * (pitting - .5) + .16 * (streak - .5);
        height += .09 * grit + .12 * pitting;
        if (slab) {
          const X = 8 * u - 4, Z = 3 - 6 * v;
          const seam = Math.min(abs(X - Math.round(X)), abs(Z - Math.round(Z))) < .012;
          const split = abs(stain + .07 * pitting + .012 * grit - .41) < .009 && pitting < .44;
          const oil = hypot((X + 2.15) * .65, Z - .8) < .36 + .37 * stain + .18 * pitting;
          const lane = abs(abs(X) - .75) < .045 && Z > -2.35;
          const caution = X < -1.1 && X > -3.65 && abs(Z - 1.23) < .135 && sin(16 * (X + Z)) > 0;
          if ((lane || caution) && pitting * .7 + grit * .3 > .31) color = stripe;
          if (oil) { shade *= .47; gloss = .71; }
          if (seam || split) { shade *= .46; height -= .42; }
        } else if (brick) {
          const course = floor(8 * v), joint = (4 * u + .5 * (course % 2)) % 1;
          const mortar = 8 * v - course < .08 || joint < .036;
          shade *= mortar ? .57 : .78 + .29 * grain(floor(4 * u + .5 * (course % 2)), course);
          if (mortar) height -= .32;
        } else if (metalness > 0) {
          wear = Math.min(1, Math.max(0, (stain * .4 + pitting * .32 + streak * .17 + grit * .11 - .62) * 10));
          height -= .23 * wear;
        }
      }
      for (let k = 0; k < 3; k++) {
        albedo[4 * i + k] = 255 * shade * (color[k] * (1 - wear) + [.56, .26, .12][k] * wear);
      }
      orm.set([255, 246 - 55 * stain - 20 * grit + 70 * wear - 180 * gloss, 255 - 210 * wear, 255], 4 * i);
      albedo[4 * i + 3] = 255;
      relief[i] = height;
    }
    for (let i = 0; i < count; i++) {
      const row = i - i % size;
      const dx = relief[row + (i + size - 1) % size] - relief[row + (i + 1) % size];
      const dy = relief[(i + count - size) % count] - relief[(i + size) % count];
      const length = 127 / hypot(dx, dy, 1);
      normal.set([128 + dx * length, 128 + dy * length, 128 + length, 255], i * 4);
    }
    function map(data, role) {
      const tex = new THREE.DataTexture(new Uint8Array(data.buffer), size, size);
      tex.name = name + "_" + role;
      if (role === "Albedo") tex.colorSpace = THREE.SRGBColorSpace;
      tex.wrapS = tex.wrapT = THREE.RepeatWrapping;
      tex.minFilter = THREE.LinearMipmapLinearFilter;
      tex.magFilter = THREE.LinearFilter;
      tex.generateMipmaps = true;
      tex.needsUpdate = true;
      return tex;
    }
    const packed = map(orm, "ORM");
    return new THREE.MeshStandardMaterial({
      name, roughness, metalness, map: map(albedo, "Albedo"),
      roughnessMap: packed, metalnessMap: packed, normalMap: detailed ? map(normal, "Normal") : null,
    });
  }
  const concrete = finish("GraniteAggregate", "#98978a", .95, 0);
  const paint = finish("MillEnamel", spec.primary, .63, .18);
  const brass = finish("SignalOchre", spec.accent, .5, .36);
  const iron = finish("BlackenedIron", "#495458", .73, .62);
  const copper = finish("OxidisedCopper", "#c36236", .71, .44);
  const plaster = finish("Limewash", "#e8d7ae", .96, 0);
  const steel = finish("MachinedSteel", "#c1ced0", .38, .76);

  function group(parent, name, x = 0, y = 0, z = 0) {
    const node = new THREE.Group();
    node.name = name;
    node.position.set(x, y, z);
    parent.add(node);
    return node;
  }
  function part(parent, name, material, ...pieces) {
    const geometry = new THREE.BufferGeometry(), indices = [], shapes = pieces.flat();
    let offset = 0;
    for (const shape of shapes) {
      const count = shape.attributes.position.count;
      for (let i = 0; i < (shape.index?.count ?? count); i++) indices.push(offset + (shape.index ? shape.index.getX(i) : i));
      offset += count;
    }
    geometry.setIndex(indices);
    for (const key of ["position", "normal", "uv"]) {
      const width = shapes[0].attributes[key].itemSize, data = new Float32Array(width * offset);
      let start = 0;
      for (const shape of shapes) {
        const values = shape.attributes[key].array;
        data.set(values, start);
        start += values.length;
      }
      geometry.setAttribute(key, new THREE.BufferAttribute(data, width));
    }
    const mesh = new THREE.Mesh(geometry, material);
    geometry.computeBoundingBox();
    geometry.boundingBox.getCenter(mesh.position);
    geometry.center();
    mesh.name = name;
    parent.add(mesh);
    return mesh;
  }
  function box(x, y, z, w, h, d) {
    const geo = new THREE.BoxGeometry(w, h, d), { uv, normal } = geo.attributes;
    for (let i = 0; i < uv.count; i++) {
      const width = normal.getX(i) ? d : w, height = normal.getY(i) ? d : h;
      uv.setXY(i, uv.getX(i) * Math.max(.18, width) + x, uv.getY(i) * Math.max(.18, height) + y);
    }
    return geo.translate(x, y, z);
  }
  function plate(points, depth, z = 0) {
    const shape = new THREE.Shape(points.map(([x, y]) => new THREE.Vector2(x, y)));
    return new THREE.ExtrudeGeometry(shape, { depth, bevelEnabled: false }).translate(0, 0, z - depth / 2);
  }
  function beam(ax, ay, bx, by, z, w, d) {
    return box(0, 0, 0, hypot(bx - ax, by - ay), w, d)
      .rotateZ(Math.atan2(by - ay, bx - ax)).translate((bx + ax) / 2, (by + ay) / 2, z);
  }
  function facets(r) {
    return Math.min(segments, r < .085 ? 12 : r < .18 ? 16 : r < .36 ? 24 : 32);
  }
  function drum(x, y, z, r, h, top = r) {
    return new THREE.CylinderGeometry(top, r, h, facets(Math.max(r, top))).translate(x, y, z);
  }
  function disc(x, y, z, r, depth, n = facets(r)) {
    return new THREE.CylinderGeometry(r, r, depth, n).rotateX(PI / 2).translate(x, y, z);
  }
  function ring(x, y, z, r, tube) {
    return new THREE.TorusGeometry(r, tube, detailed ? 6 : 5, facets(r)).translate(x, y, z);
  }
  function pipe(radius, points) {
    const curve = new THREE.CatmullRomCurve3(points.map(p => new THREE.Vector3(...p)));
    const steps = radius < .02 ? 2 : radius < .034 ? 4 : 6;
    const tubularSegments = points.length * (detailed ? steps : 3);
    const radialSegments = radius < .04 ? 6 : 8;
    return new THREE.TubeGeometry(curve, tubularSegments, radius, radialSegments);
  }
  const scene = new THREE.Scene(), assembly = group(scene, "T2A_Assembly");
  const hall = group(assembly, "PumpHall", 0, .32);
  const slab = new THREE.BoxGeometry(8, .32, 6);
  const { uv, normal } = slab.attributes;
  for (let i = 0; i < uv.count; i++) {
    if (normal.getY(i) !== 1) uv.setXY(i, .008 + uv.getX(i) * .109, .008 + uv.getY(i) * .14);
  }
  part(assembly, "T2A_Part_Floor", concrete, slab.translate(0, .16, 0));

  const rear = group(hall, "FoundryFacade", 0, 0, -2.45);
  for (const sign of sides) {
    const id = sign < 0 ? "West" : "East", bay = group(rear, id + "Bay", sign * 2.4);
    const arc = r => series(segments / 2 + 1, i => [r * cos(tau * i / segments), 2.58 + r * sin(tau * i / segments)]);
    const opening = [[1.08, 1.25], ...arc(1.08), [-1.08, 1.25]];
    part(bay, id + "Dado", paint, box(-.025 * sign, .625, 0, 2.79, 1.25, .28));
    part(bay, id + "Arch", plaster, plate([[-1.5, 1.25], [-1.5, 4.1], [1.5, 4.1], [1.5, 1.25], ...opening], .24));
    part(bay, id + "Sash", iron, box(0, 1.29, 0, 2.42, .1, .39), box(0, 2.58, 0, 2.21, .07, .148),
      sides.map(s => box(s * 1.065, 1.92, 0, .06, 1.32, .12)), plate([...arc(1.09), ...arc(1.035).reverse()], .136));
    if (detailed) {
      part(bay, id + "Fanlight", iron, box(0, 1.94, 0, 2.14, .041, .075),
        [-.535, 0, .535].map(x => box(x, 1.95, 0, .042, 1.28, .078)),
        series(5, i => beam(0, 2.58, 1.06 * cos((i + 1) * PI / 6), 2.58 + 1.06 * sin((i + 1) * PI / 6), 0, .04, .08)));
      part(bay, id + "Lintel", copper, plate([...arc(1.22), ...arc(1.096).reverse()], .026, .13),
        sides.map(s => box(s * 1.155, 1.96, .13, .124, 1.25, .027)));
      const lower = [[-1.04, 1.33], [-.54, 1.33], [-.54, 1.63], [-.73, 1.52], [-.82, 1.76], [-1.04, 1.92]];
      const upper = [[.54, 2.57], [1.04, 2.57], [1.04, 2.06], [.97, 2.32], [.75, 2.42], [.67, 2.24]];
      part(bay, id + "ScatteredPanes", steel, plate(lower, .016).translate(sign > 0 ? .535 : 0, 0, 0),
        plate(upper, .016).translate(sign > 0 ? -.535 : 0, 0, 0));
    }
  }
  const posts = [-3.86, -.89, .89, 3.86];
  part(rear, "RivetedPiers", iron, posts.map(x => box(x, 2.07, 0, .18, 4.14, .35)),
    box(0, 4.17, 0, 7.96, .14, .42), box(0, 2.44, 0, 1.65, .14, .36));
  part(rear, "Transom", paint, box(0, 3.305, 0, 1.62, 1.59, .24));
  part(rear, "BayPlate", iron, box(0, 3.24, .14, 1.28, .88, .06));
  part(rear, "Bay07", brass, sides.map(s => box(-.26 + s * .15, 3.24, .18, .088, .57, .025)),
    sides.map(s => box(-.26, 3.24 + s * .25, .18, .22, .086, .025)),
    plate([[.036, 3.53], [.45, 3.53], [.45, 3.44], [.21, 2.95], [.1, 2.95], [.34, 3.44], [.036, 3.44]], .025, .18));
  const door = group(rear, "T2A_Part_Door", -.77, 0, .185);
  door.rotation.y = -PI * .56;
  part(door, "DoorLeaf", paint, box(.77, 1.18, -.054, 1.52, 2.32, .084));
  part(door, "HingeBarrels", steel, [.38, 1.98].map(y => drum(0, y, 0, .037, .23)));
  part(door, "Latch", brass, sides.map(s => disc(1.37, 1.11, -.054 + s * .075, .06, .095)),
    sides.map(s => box(1.27, 1.11, -.054 + s * .126, .25, .035, .034)));
  if (detailed) {
    part(rear, "CastHinges", iron, [.38, 1.98].map(y => box(-.83, y, .184, .09, .16, .056)));
    part(door, "StrapIron", iron, [.38, 1.98].map(y => box(.76, y, -.054, 1.51, .11, .118)),
      sides.map(s => beam(.07, .435, 1.44, 1.925, -.054 + .05 * s, .103, .029)));
    part(rear, "PierCaps", copper, posts.flatMap(x => [box(x, .19, 0, .25, .35, .46), box(x, 3.95, 0, .28, .24, .46)]));
    part(rear, "AnchorStuds", steel, posts.flatMap(x => [.43, 1.1, 2.32, 2.56, 3.73].map(y => disc(x, y, .18, .036, .03, 6))));
    const service = group(rear, "OutsideServices", 0, 0, -.24);
    part(service, "RainwaterLeader", copper, drum(-3.66, 2.05, 0, .078, 3.86),
      drum(-3.66, 4.05, 0, .079, .19, .174), drum(-3.66, .16, -.04, .12, .32));
    part(service, "WallClamps", iron, [.42, 1.72, 3.12].map(y => drum(-3.66, y, 0, .096, .067)),
      [.42, 1.72, 3.12].map(y => box(-3.66, y, .105, .165, .056, .113)));
    part(service, "Isolator", iron, box(1.31, .84, .019, .54, .716, .217), box(1.31, 1.2, 0, .592, .044, .306));
    part(service, "SwitchCover", copper, box(1.31, .84, -.107, .484, .619, .048));
    part(service, "Breaker", brass, box(1.31, .953, -.148, .115, .075, .084),
      box(0, 0, 0, .04, .186, .04).rotateX(.55).translate(1.31, .892, -.184), box(1.31, .816, -.228, .169, .05, .046));
    part(service, "BraidedCable", iron, pipe(.026, [[1.31, 1.21, 0], [1.147, 1.37, 0], [1.08, 1.88, 0],
      [.996, 3.71, 0], [.72, 3.92, .087], [-1.34, 3.59, -.11], [-3.44, 3.97, .081]]),
      pipe(.036, [[1.324, .529, 0], [1.38, .318, -.01], [1.81, .237, -.063], [2.229, .438, .123]]));
  }

  const canopy = group(hall, "WestGantry", -3.82);
  part(canopy, "Runway", iron, box(0, 2.01, 1.37, .19, 4.02, .2), box(0, 4.1, -.46, .21, .19, 3.97),
    box(1.18, 4.13, 1.37, 2.55, .16, .16), beam(0, 3.17, .91, 4.07, 1.37, .126, .12));
  if (detailed) {
    part(canopy, "HoistTrack", copper, box(2.39, 4.22, -.5, .116, .116, 4.02), box(1.18, 4.236, 1.37, 2.56, .059, .24));
    part(canopy, "SkylightRibs", steel, series(4, i => box(1.2, 4.24, -2 + .89 * i, 2.49, .092, .081)));
    const folds = series(33, i => [-.05 + i * .078, 4.284 + .048 * (i % 2)]);
    part(canopy, "CorrugatedRemnant", paint, plate([...folds, ...folds.map(([x, y]) => [x, y + .024]).reverse()], 1.36, -1.80));
    part(canopy, "Flashing", copper, box(1.2, 4.309, -2.442, 2.57, .117, .11));
    part(canopy, "LooseFlex", iron, pipe(.023, [[0, 4.1, 1.37], [.91, 3.7, 1.37], [2.1, 4.13, 1.37]]),
      pipe(.024, [[2.1, 4.13, 1.37], [2.09, 3.7, 1.37], [2.04, 3.35, 1.37]]),
      pipe(.03, [[2.4, 4.22, 1.37], [2.47, 3.59, .06], [2.82, 3.57, -1.51], [2.92, 4.13, -2.45]]));
    part(canopy, "EnamelShade", paint, drum(2.04, 3.27, 1.37, .29, .19, .09), drum(2.04, 3.39, 1.37, .06, .11));
    part(canopy, "PorcelainRim", plaster, drum(2.04, 3.17, 1.37, .30, .029), drum(2.04, 3.116, 1.37, .08, .091));
  }

  function turned(profile, divisions = segments) {
    return new THREE.LatheGeometry(profile.map(([r, h]) => new THREE.Vector2(r, h)), divisions);
  }
  const engine = group(hall, "ReciprocatingPump", -2.38, 0, -.31);
  engine.rotation.y = .18;
  part(engine, "CastBed", iron, box(0, .104, 0, 2.36, .208, 1.58), box(0, .25, 0, 2.19, .104, 1.41));
  part(engine, "PumpStandard", paint,
    plate([[-.91, .28], [-.61, .58], [-.34, 2.67], [.34, 2.67], [.61, .58], [.91, .28]], .75),
    box(0, 2.6, .37, .86, .24, 1.24), drum(0, 2.98, .76, .36, .69));
  part(engine, "StuffingBox", steel, drum(0, 2.46, .76, .16, .19), drum(0, 2.21, .76, .078, .42),
    drum(0, 3.33, .76, .4, .089), drum(0, 2.72, .76, .405, .093));
  part(engine, "Journal", iron, disc(0, 1.38, .39, .27, .23), disc(0, 1.38, .55, .114, .45));
  const wheel = group(engine, "T2A_Part_Flywheel", 0, 1.38, .56);
  const rim = [[.87, -.09], [.96, -.09], [.99, -.055], [.99, .055], [.96, .09], [.87, .09], [.87, -.09]];
  part(wheel, "FlywheelRim", copper, turned(rim, segments * 2).rotateX(PI / 2));
  const spoke = [[.115, -.067], [.51, -.04], [.89, -.14], [.89, -.032], [.51, .076], [.115, .094]];
  part(wheel, "CurvedSpokes", copper, series(8, i => plate(spoke, .119).rotateZ(i * PI / 4)), disc(0, 0, 0, .2, .222));
  part(wheel, "Eccentric", brass, disc(.335, -.087, .09, .107, .19), disc(0, 0, .121, .15, .046),
    beam(0, 0, .335, -.087, .081, .18, .056));
  const rod = group(engine, "T2A_Part_ConnectingRod", .335, 1.293, .774);
  part(rod, "Pitman", steel, beam(0, 0, -.335, .762, 0, .107, .076), disc(0, 0, 0, .115, .098), disc(-.335, .762, 0, .108, .102));
  part(rod, "WristPins", iron, disc(0, 0, .044, .062, .08, 8), disc(-.335, .762, .046, .054, .075, 8));
  if (detailed) {
    part(wheel, "RimBead", brass, ring(0, 0, .09, .928, .018), ring(0, 0, .083, .873, .015));
    part(wheel, "BalanceBolts", steel, series(8, i => disc(.92 * cos(i * PI / 4), .92 * sin(i * PI / 4), .113, .036, .045, 6)));
    part(engine, "Feet", copper, sides.flatMap(s => sides.map(t => drum(s * .99, .32, t * .62, .069, .064))));
    part(engine, "CoolingFins", iron, series(5, i => drum(0, 2.83 + i * .096, .76, .379, .034)));
    part(engine, "SuctionMain", copper, pipe(.1, [[-.97, .25, -.27], [-.97, 2.51, -.27], [-.87, 2.95, -.16],
      [-.58, 3, .32], [-.25, 3, .76]]), drum(-.97, .4, -.27, .152, .123), drum(-.97, 1.84, -.27, .134, .082));
    part(engine, "DeliveryMain", brass, pipe(.068, [[.24, 3.18, .73], [.72, 3.18, .67], [.92, 2.94, .43],
      [.92, 2.31, -.08], [.92, 1.12, -.39], [.71, .88, -.83], [.33, .88, -2.03]]));
  }

  const tank = group(hall, "AirReceiver", 2.62, 0, -1.35);
  part(tank, "PressureVessel", paint, turned([[.22, .17], [.47, .26], [.58, .4], [.61, .55],
    [.61, 2.18], [.59, 2.33], [.51, 2.48], [.32, 2.6], [.112, 2.64]]));
  part(tank, "SkirtAndBands", iron, drum(0, .18, 0, .52, .36), drum(0, .073, 0, .68, .143),
    [.55, 2.18].map(y => drum(0, y, 0, .637, .114)), drum(0, 2.7, 0, .132, .19));
  part(tank, "ReliefPipe", copper, pipe(.081, [[0, 2.71, 0], [0, 2.95, 0], [.24, 3.19, 0], [.76, 3.19, 0],
    [1, 2.93, 0], [1, .57, 0], [.84, .34, 0], [.41, .34, 0]]));
  part(tank, "Meter", brass, disc(0, 1.75, .61, .273, .152), ring(0, 1.75, .705, .236, .036));
  part(tank, "Dial", steel, disc(0, 1.75, .7, .226, .036));
  if (detailed) {
    const marks = series(13, i => PI * (i / 8 - .25));
    part(tank, "Graduations", iron, marks.map(a => beam(.157 * cos(a), .157 * sin(a), .195 * cos(a), .195 * sin(a), .72, .011, .01)
      .translate(0, 1.75, 0)), disc(0, 1.75, .735, .034, .027));
    part(tank, "NeedleAtZero", copper, beam(-.14, 1.623, .04, 1.78, .731, .018, .014));
    part(tank, "SightGlass", steel, drum(-.435, 1.34, .498, .032, 1.33),
      [.716, 1.96].map(y => disc(-.435, y, .44, .067, .24)));
    part(tank, "UnionNuts", brass, [.81, 1.86, 2.69].map(y => drum(1, y, 0, .13, .094)), disc(1, 1.32, .16, .075, .37));
    const valve = group(tank, "T2A_Part_Valve", 1, 1.32, .37);
    part(valve, "Handwheel", copper, ring(0, 0, 0, .204, .028), disc(0, 0, 0, .052, .073),
      series(3, i => box(.1, 0, 0, .2, .036, .031).rotateZ(i * tau / 3)));
  }

  const bench = group(hall, "FittersBench", 2.51, 0, .59);
  bench.rotation.y = -.26;
  part(bench, "BenchFrame", iron, box(0, .85, 0, 2.32, .094, .91), box(0, .2, -.04, 2.12, .06, .67),
    sides.flatMap(u => sides.map(v => box(u * 1.04, .41, v * .334, .096, .82, .091))));
  part(bench, "ToolChest", paint, box(.567, .505, -.04, .84, .55, .691));
  if (detailed) {
    part(bench, "DrawerFronts", paint, box(.567, .506, .33, .78, .152, .074), box(.567, .327, .33, .78, .152, .074));
    part(bench, "DrawerPulls", steel, [.33, .51].map(y => box(.567, y, .38, .25, .036, .047)));
    const tray = group(bench, "T2A_Part_Drawer", .567, .679, .553);
    part(tray, "OpenTray", paint, box(0, -.066, 0, .75, .032, .51), box(0, 0, .24, .78, .168, .044),
      sides.map(s => box(.358 * s, 0, 0, .037, .13, .488)));
    part(tray, "Pull", steel, box(0, 0, .27, .25, .038, .064));
    part(tray, "LooseSockets", iron, series(5, i => disc(.112 * i - .22, -.006, -.054 + .09 * grain(i, 4), .046, .134, 6)));
    const vice = group(bench, "BenchVice", -.766, .896, .195);
    part(vice, "SlidingJaw", paint, drum(0, .049, 0, .238, .096), box(0, .154, 0, .47, .13, .218),
      sides.map(s => box(.184 * s, .261, 0, .109, .136, .266)));
    part(vice, "LeadScrew", steel, drum(0, 0, 0, .043, .72).rotateZ(PI / 2).translate(0, .142, 0),
      drum(.334, .142, 0, .016, .39), sides.map(s => box(.112 * s, .305, 0, .041, .069, .269)));
    part(bench, "LongSpoutOiler", copper, drum(.1, 1.01, -.05, .11, .231, .078),
      pipe(.014, [[.105, 1.105, -.05], [.125, 1.18, -.05], [.306, 1.278, -.05]]), ring(-.002, 1.035, -.05, .079, .012));
    part(bench, "Spares", brass, [.59, .88].map(x => ring(0, 0, 0, .137, .032)
      .rotateX(PI / 2).translate(x, .897 + .032 * cos(PI / 6), x - .734)));

    const drums = group(hall, "OilStores", 3.22, 0, 2.11);
    part(drums, "OilDrum", copper, drum(0, .452, 0, .34, .904));
    part(drums, "RollingHoops", iron, [.026, .29, .625, .895].map(y => drum(0, y, 0, .355, .043)), drum(.183, .928, 0, .055, .034));
    part(drums, "InventoryBand", brass, drum(0, .456, 0, .343, .14));
    function onDeck(name, material, geometry) {
      const item = part(hall, name, material, geometry);
      item.position.y = -item.geometry.boundingBox.min.y;
    }
    onDeck("CoiledHose", iron, pipe(.034, [[3.61, .343, -1.34], [3.74, .08, -.49], [3.79, .042, .69],
      [3.22, .044, 1.54], [2.43, .04, 1.57], [1.32, .036, 1.71], [1.27, .04, 2.49], [2.25, .041, 2.63],
      [2.63, .039, 2.14], [2.23, .04, 1.82], [1.62, .043, 1.92], [1.57, .042, 2.28], [1.96, .045, 2.39]]));
    onDeck("HoseCoupler", brass, drum(0, 0, 0, .059, .16).rotateZ(-1.37).translate(1.97, 0, 2.39));

    const ivy = finish("SelfSeededIvy", "#7e9746", .81, 0);
    const vines = group(hall, "EncroachingIvy");
    function runner(x, y, z, n, phase) {
      const path = series(n, i => [x + .121 * sin(i * .61 + phase), y - i * .119, z + .026 * cos(i)]);
      return [pipe(.014, path), ...path.map(([a, b, c], i) => {
        const length = .124 + .14 * grain(i, n);
        return plate([[0, 0], [-.078, -.031], [-.056, -.12], [0, -length], [.062, -.123], [.08, -.042]], .012)
          .rotateY(.65 * cos(i)).rotateZ((i % 2 ? -1 : 1) * (.33 + .83 * grain(i, 13))).translate(a, b, c);
      })];
    }
    part(vines, "HangingIvy", ivy, runner(3.66, 4.19, -2.226, 23, 0), runner(3.43, 4.17, -2.243, 13, 1),
      runner(-3.7, 4.13, 1.482, 17, .63), runner(-3.41, 4.124, 1.474, 9, .04));
    part(hall, "FallenBricks", plaster, series(12, i => {
      const x = -3.855 + .32 * (i % 3) + .08 * grain(i, 31);
      const z = 1.681 + .34 * floor(i / 3) + .10 * grain(i, 24);
      const h = .049 + .062 * grain(i, 53);
      return box(0, 0, 0, .08 + .13 * grain(i, 41), h, .104).rotateY(i * 1.7).translate(x, h / 2, z);
    }));
  }
  return scene;
}
