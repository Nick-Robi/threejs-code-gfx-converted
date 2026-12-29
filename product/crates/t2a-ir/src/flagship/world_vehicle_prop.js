function buildFlagshipCategory(c) {
  const { palette, spec } = c;
  c.paint = finish(c, palette.primary, "paint");
  c.dark = finish(c, "#151c29", "leather");
  c.glass = finish(c, "#244258", "paint");
  c.chrome = finish(c, "#a6b0bd", "metal");
  c.gold = finish(c, palette.accent, "metal");
  c.light = finish(c, "#ffdfa2", "glow");
  c.red = finish(c, "#e32b35", "glow");
  c.panel = (group, name, at, size, mat, power = .28) => put(c, group, name, bevel(c, at, size, power, 16), mat);
  c.rod = (group, name, path, radius, mat, axis = [1, 0, 0]) =>
    put(c, group, name, loftRibbon(c, path.map(([x, y, z, r = radius]) => [x, y, z, r, r]), axis, c.detailed ? 12 : 8), mat);
  c.tube = (group, name, path, mat, power = 1, axis = [1, 0, 0]) => put(c, group, name,
    loftClosed(c, smoothRows(path, c.detailed ? 4 : 2), c.detailed ? 40 : 24, { across: axis, power }), mat);
  c.disc = (group, name, center, radius, depth, mat) => {
    const [x, y, z] = center;
    const rows = [[-1, .86], [-.8, 1], [.8, 1], [1, .86]].map(([t, r]) => [x + t * depth / 2, y, z, r * radius, r * radius]);
    return put(c, group, name, loftClosed(c, rows, c.detailed ? 48 : 28, { across: [0, 1, 0] }), mat);
  };
  c.ring = (group, name, at, r, width, mat, turn = 0) => {
    const g = new c.T.TorusGeometry(r, width, c.detailed ? 12 : 8, c.detailed ? 56 : 32);
    put(c, group, name, g.rotateY(turn).translate(...at), mat);
  };
  switch (spec.preset) {
    case "mecha_strider": return strider(c);
    case "vintage_fighter": return aircraft(c);
    case "katana_rack": return displayRack(c);
    case "ornate_lantern": return lantern(c);
    default: return spec.category === "vehicle" ? grandTourer(c) : lantern(c);
  }
}

function grandTourer(c) {
  const { detailed, paint, dark, glass, chrome, gold, red, panel, rod, tube, disc, ring } = c;
  const body = part(c, "Monocoque"), mounts = part(c, "Mounts"), brakes = part(c, "Brakes");
  const axleZ = front => front ? 1.389 : -1.404;
  const profile = [[-2.27, .53, .65, .16], [-2.17, .515, .89, .26], [-1.83, .49, 1, .321],
    [-1.38, .49, 1.023, .348], [-.96, .453, .96, .318], [-.48, .409, .915, .294],
    [.08, .414, .91, .294], [.74, .427, .945, .283], [1.31, .45, 1, .34], [1.71, .411, .961, .284],
    [2.067, .335, .895, .204], [2.26, .289, .683, .127], [2.31, .281, .413, .071]];
  const sections = profile.map(([z, y, w, depth]) => [0, y, z, w, depth]);
  const belt = smoothRows(sections, detailed ? 14 : 10);
  const lampX = z => .702 - .46 * (z - 1.86);
  const surface = (x, z, row) => {
    const ratio = Math.abs(x / row[3]), top = Math.sqrt(saturate(1 - ratio ** (2 / .58)));
    const arch = Math.exp(-(((Math.abs(z) - 1.39) / .59) ** 2));
    const recess = Math.exp(-(((Math.abs(x) - lampX(z)) / .14) ** 4 + ((z - 1.86) / .25) ** 4));
    return row[1] + row[4] * top ** .58 + top * (.155 * Math.exp(-(((ratio - .78) / .2) ** 2)) * arch
      - .055 * (1 - ratio) - .046 * recess);
  };
  const deck = (x, z) => {
    const i = belt.findIndex(row => row[2] >= z), a = belt[i - 1], b = belt[i];
    return surface(x, z, a.map((v, j) => v + (b[j] - v) * (z - a[2]) / (b[2] - a[2])));
  };
  const hull = loftClosed(c, belt, detailed ? 96 : 72, {
    across: [1, 0, 0], power: .58, warp(p, a, t, row) {
      p.z = row[2];
      p.y = Math.cos(a) < 0 ? surface(p.x, p.z, row) : row[1] - row[4] * Math.abs(Math.cos(a)) ** .58;
      const arch = Math.exp(-(((Math.abs(p.z) - 1.393) / .448) ** 4));
      p.x *= 1 + .075 * arch * ease((p.y - .51) / .24) * ease((Math.abs(p.x) - .66) / .23);
      const dz = p.z - axleZ(p.z > 0);
      const cut = 1 - ease((Math.hypot(dz, Math.max(0, p.y - .376)) - .413) / .054);
      const pocket = 1 - ease((Math.abs(p.z) - .819) / .125);
      const inset = (limit, blend) => Math.sign(p.x) * Math.max(0, Math.abs(p.x) - limit) * blend;
      p.x -= inset(.69, cut * .84);
      p.x -= inset(.772, pocket * .64);
      if (Math.cos(a) < 0) {
        const cabin = (1 - ease((Math.abs(p.x) - .52) / .18)) * (1 - ease((Math.abs(p.z + .19) - .69) / .29));
        p.y += (.338 - p.y) * cabin;
      }
      p.z -= .116 * ease((p.z - 2.04) * 4) * ease((.65 - Math.abs(p.x)) * 9) * ease((.46 - p.y) * 10);
    }
  });
  put(c, body, "Coachwork", hull, paint);
  const carbon = finish(c, "#202431", "matte"), tint = finish(c, "#152735", "paint").clone();
  const slat = finish(c, "#455362", "metal"), led = finish(c, "#c6f8ff", "glow");
  Object.assign(tint, { transparent: true, opacity: .42, depthWrite: false });
  const cabin = [[.58, -.24, .816, 1.34], [.725, -.244, .798, 1.21], [.958, -.272, .71, .878],
    [1.129, -.298, .604, .561], [1.174, -.31, .522, .402]];
  const greenhouse = cabin.map(([h, z, w, r]) => [0, h, z, w, r]);
  put(c, body, "Greenhouse", loftClosed(c, smoothRows(greenhouse, detailed ? 4 : 2), detailed ? 56 : 32, { power: .55 }), tint);
  put(c, body, "RoofSkin", loftClosed(c, [[0, 1.108, -.299, .619, .595], [0, 1.15, -.307, .594, .518],
    [0, 1.186, -.321, .507, .394], [0, 1.208, -.328, .299, .24]], 36, { power: .56 }), paint);
  put(c, body, "Splitter", loftClosed(c, [[0, .121, 2.047, .892, .293], [0, .142, 2.047, .909, .315],
    [0, .174, 2.047, .887, .293]], 32, { power: .36, warp(p) { p.z -= .026 * p.x ** 2; } }), carbon);
  const throat = [[0, .272, 2.12, .59, .122], [0, .276, 2.238, .63, .122], [0, .28, 2.303, .654, .144]];
  put(c, body, "Intake", loftClosed(c, throat, 32, { across: [1, 0, 0], shell: .027, power: .45,
    warp(p) { p.x *= 1.24 - .9 * p.y; p.z -= .17 * p.x ** 2; }
  }), carbon);
  panel(body, "IntakeCore", [0, .28, 2.18], [1.184, .195, .125], dark);
  for (let j = -2; j <= 2; j++) {
    const path = [-1, -.5, 0, .5, 1].map(u => [.57 * u, .278 + j * .034, 2.257 - .023 * u * u, .006, .019]);
    put(c, body, "IntakeSlat" + j, loftClosed(c, path, 8, { across: [0, 1, 0], power: .52 }), slat);
  }
  panel(body, "Diffuser", [0, .267, -2.125], [1.77, .18, .412], carbon);
  panel(body, "RearValance", [0, .46, -2.217], [1.682, .399, .154], carbon);
  panel(body, "RearBar", [0, .562, -2.297], [1.56, .043, .048], red);
  const foil = [-1, -.7, 0, .7, 1].map(u => [u * .963, .979 + .068 * u ** 2, -2.117 + .14 * u ** 2, .029, .159]);
  put(c, body, "GTWing", loftRibbon(c, foil, [0, 1, 0], 12), carbon);
  for (const d of [-1, 1]) {
    const tag = d > 0 ? "L" : "R";
    const door = part(c, "Door_" + tag, [d * .889, .532, .72]);
    tube(door, "DoorSkin" + tag, [[d * .013, -.036, -1.477, .04, .12], [d * .004, -.066, -1.14, .052, .202],
      [d * .005, -.061, -.42, .054, .214], [d * .006, -.01, 0, .048, .126]], paint, .71);
    panel(door, "FlushPull" + tag, [d * .056, .051, -1.18], [.032, .037, .218], chrome);
    rod(door, "MirrorArm" + tag, [[d * .016, .052, -.23], [d * .118, .232, -.302]], .032, dark);
    put(c, door, "Mirror" + tag, oval(c, [d * .167, .234, -.313], [.145, .065, .093]), paint);
    for (const y of [.452, .586]) {
      panel(mounts, "Hinge" + tag + y, [d * .835, y, .708], [.158, .055, .062], slat);
    }
    for (const [name, f, thickness] of [["A", .82, .037], ["B", -.24, .024], ["C", -.85, .061]]) {
      const width = (1 - Math.abs(f) ** (2 / .55)) ** (.55 / 2);
      const path = cabin.map(([h, z, w, r], i) => {
        const x = w * width;
        if (i === cabin.length - 1) return [d * (x - .018), h - .025, z + r * f, thickness * .5];
        const inset = i === cabin.length - 2 ? thickness : 0;
        return [d * (x - .32 * inset), h - .52 * inset, z + (r - .4 * inset) * f];
      });
      rod(body, name + "Pillar_" + tag, path, thickness, name === "B" ? carbon : paint, [0, 0, 1]);
    }
    rod(body, "Sill" + tag, [[d * .766, .203, -.92], [d * .876, .161, 0], [d * .771, .214, .917]], .052, carbon);
    tube(door, "AirScoop" + tag, [[d * .048, -.077, -1.505, .027, .093], [d * .066, -.114, -1.42, .038, .131],
      [d * .055, -.164, -1.234, .028, .09], [d * .049, -.244, -.797, .02, .018]], dark, .71);
    rod(door, "ScoopEdge" + tag, [[d * .057, .018, -1.47], [d * .061, -.076, -1.199],
      [d * .051, -.239, -.809]], .016, paint);
    const lens = (z, offset, y) => {
      const x = lampX(z) + offset;
      return [d * x, deck(x, z) + y, z];
    };
    const stations = [[1.716, .021], [1.768, .084], [1.856, .153], [2.023, .147], [2.121, .121], [2.157, .047]];
    for (const rim of [true, false]) {
      const points = stations.map(([z, w]) => [0, rim ? -.009 : .005, z, w * (rim ? 1 : .87), rim ? .038 : .035]);
      const g = loftClosed(c, smoothRows(points, detailed ? 3 : 2), 16, {
        across: [1, 0, 0], power: .63, warp(p) {
          p.x += d * lampX(p.z);
          p.y += deck(Math.abs(p.x), p.z);
        }
      });
      put(c, body, (rim ? "Headlamp" : "Lens") + tag, g, rim ? dark : glass);
    }
    for (const [i, line] of [[[1.773, .05], [1.861, .1], [2.023, .1], [2.108, .048], [2.115, -.089]],
      [[1.916, -.064], [2.015, -.06], [2.057, -.085]]].entries()) {
      const path = line.map(([z, x]) => lens(z, x, .043));
      rod(body, "RunningLight" + tag + i, path, i ? .009 : .013, led, [0, 1, 0]);
    }
    rod(body, "WingMount" + tag, [[d * .569, .665, -1.906], [d * .587, .86, -2.023],
      [d * .613, 1.018, -2.069]], .041, carbon);
    panel(body, "Endplate" + tag, [d * .976, 1.042, -1.984], [.04, .144, .358], paint);
    const exhaust = [[d * .59, .292, -2.383, .119, .067], [d * .59, .292, -2.194, .124, .077]];
    put(c, body, "Tailpipe" + tag, loftClosed(c, exhaust, 24, { shell: .013, across: [1, 0, 0] }), chrome);
    panel(body, "ExhaustCore" + tag, [d * .59, .292, -2.33], [.23, .119, .05], dark, .79);
    for (let i = 0; i < 3; i++) {
      panel(body, "Strake" + tag + i, [d * (.105 + .138 * i), .181, -2.129], [.032, .147, .455], carbon);
    }
    for (const front of [true, false]) {
      const code = (front ? "F" : "R") + tag, z = axleZ(front);
      const wheel = part(c, "Wheel_" + code, [d * .934, .376, z]);
      const barrel = (name, rows, thickness, mat) => put(c, wheel, name + code,
        loftClosed(c, rows.map(([x, r]) => [d * x, 0, 0, r, r]), detailed ? 48 : 28, { across: [0, 1, 0], shell: thickness }), mat);
      barrel("Tyre", [[-.143, .337], [-.121, .366], [-.084, .376], [.084, .376], [.121, .366], [.143, .331]], .066, dark);
      barrel("Rim", [[.028, .269], [.109, .281], [.143, .29], [.154, .288]], .021, slat);
      disc(wheel, "Rotor" + code, [d * .065, 0, 0], .227, .032, slat);
      disc(mounts, "Spindle" + code, [d * .846, .376, z], .048, .34, slat);
      const lacquer = finish(c, "#ef4233", "paint");
      panel(brakes, "Carrier" + code, [d * .951, .376, z - .129], [.042, .079, .217], slat);
      panel(brakes, "Bridge" + code, [d * .993, .376, z - .235], [.09, .064, .011], lacquer);
      panel(brakes, "Caliper" + code, [d * 1.034, .376, z - .201], [.026, .139, .066], lacquer);
      ring(wheel, "Lip" + code, [d * .154, 0, 0], .281, .012, chrome, Math.PI / 2);
      disc(wheel, "Hub" + code, [d * .119, 0, 0], .059, .095, gold);
      for (let j = 0; j < 5; j++) for (const sign of [-1, 1]) {
        const a = Math.PI * 2 * j / 5;
        const point = (x, r, b, w) => [d * x, Math.cos(b) * r, Math.sin(b) * r, .015, w];
        const path = [point(.145, .042, a + sign * .16, .012), point(.139, .126, a + .11 + sign * .108, .017),
          point(.158, .22, a + .13 + sign * .15, .012), point(.144, .275, a + .12 + sign * .16, .021)];
        put(c, wheel, "Spoke" + code + j + "_" + sign, loftClosed(c, path, 8, { across: [1, 0, 0], power: .47 }), chrome);
      }
    }
  }
  const cabinPart = part(c, "Cockpit"), leather = finish(c, "#86523d", "leather");
  panel(cabinPart, "Footwell", [0, .339, -.16], [1.29, .041, 1.67], dark);
  for (const d of [-1, 1]) {
    const x = d * .316, tag = d > 0 ? "L" : "R";
    const seat = [[.348, -.338, .216, .293], [.438, -.335, .228, .31], [.49, -.366, .223, .287],
      [.547, -.55, .216, .112], [.715, -.59, .223, .09], [.87, -.638, .207, .077],
      [.941, -.662, .142, .067], [1.017, -.68, .118, .064], [1.048, -.687, .09, .05]];
    put(c, cabinPart, "Bucket" + tag, loftClosed(c, smoothRows(seat.map(([y, z, w, r]) =>
      [x, y, z, w, r]), detailed ? 3 : 2), 28, { power: .56, warp(p, a) {
        const wing = ease((Math.abs(p.x - x) - .116) / .08) * Math.max(0, Math.cos(a));
        p.z += .066 * wing * ease((p.y - .5) / .1);
        p.y += .056 * wing * (1 - ease((p.y - .49) / .055));
      } }), leather);
    for (const side of [-1, 1]) rod(cabinPart, "Piping" + tag + side, [[x + .124 * side, .497, -.096],
      [x + .137 * side, .5, -.438], [x + .141 * side, .63, -.478],
      [x + .127 * side, .852, -.553], [x + .081 * side, .912, -.592]], .012, dark);
  }
  panel(cabinPart, "Console", [0, .476, -.043], [.182, .267, 1.12], dark);
  panel(cabinPart, "Shifter", [0, .611, -.061], [.082, .056, .117], chrome);
  const dash = [-1, -.65, 0, .65, 1].map(u => [u * .645, .709 - .044 * u ** 2, .509 - .18 * u ** 2, .082, .147]);
  tube(cabinPart, "Dashboard", dash, dark, .52, [0, 1, 0]);
  panel(cabinPart, "Instruments", [.31, .78, .316], [.297, .094, .05], slat);
  panel(cabinPart, "Display", [.31, .782, .287], [.242, .046, .012], led);
  const steering = part(c, "Steering", [.316, .764, .151]);
  ring(steering, "Rim", [0, 0, 0], .145, .019, dark);
  rod(cabinPart, "Column", [[.316, .764, .151], [.316, .685, .455]], .034, chrome);
  rod(steering, "Yoke", [[-.145, 0, 0], [0, 0, 0], [.145, 0, 0]], .024, gold, [0, 1, 0]);
}

function strider(c) {
  const { panel, rod, dark, chrome, paint, gold, light, disc, detailed } = c;
  const hull = part(c, "Chassis");
  panel(hull, "Pelvis", [0, 1.68, 0], [1.38, .54, .85], dark);
  put(c, hull, "Carapace", loftClosed(c, [[0, 1.75, .12, .6, .48], [0, 2.16, .05, .971, .73],
    [0, 2.64, 0, .907, .652], [0, 2.85, -.06, .61, .5]], 16, { power: .46 }), paint);
  panel(hull, "Visor", [0, 2.419, .664], [1.24, .25, .154], dark);
  panel(hull, "Optics", [0, 2.444, .749], [1.069, .059, .062], light);
  for (const d of [-1, 1]) {
    const side = d > 0 ? "L" : "R", limb = part(c, "Leg_" + side, [d * .698, 1.67, 0]);
    const knee = [d * .21, -.658, .423], ankle = [d * .29, -1.39, -.03];
    disc(limb, "Hip" + side, [0, 0, 0], .283, .45, chrome);
    disc(limb, "Knee" + side, knee, .238, .496, dark);
    disc(limb, "Bearing" + side, [d * .438, -.658, .423], .156, .105, gold);
    rod(limb, "Upper" + side, [[0, 0, 0], knee], .207, paint);
    rod(limb, "Shank" + side, [knee, ankle], .136, chrome);
    rod(limb, "Actuator" + side, [[0, 0, -.18], [d * .256, -1.36, -.18]], .083, gold);
    panel(limb, "Pad" + side, [d * .29, -1.492, .138], [.616, .356, .991], paint);
    for (let i = -1; i <= 1; i++) panel(limb, "Toe" + side + i, [d * .29 + i * .212, -1.566, .579], [.18, .204, .44], dark);
    panel(hull, "Cooler" + side, [d * .904, 2.314, -.092], [.417, .748, .995], dark);
    if (detailed) for (let j = 0; j < 8; j++) panel(hull, "Vent" + side + j, [d * 1.11, 2.069 + j * .073, -.09],
      [.065, .035, .785], chrome);
  }
}

function aircraft(c) {
  const { tube, dark, paint, glass, chrome, gold, rod, disc } = c;
  const hull = part(c, "Fuselage");
  tube(hull, "Body", [[0, .994, -3.78, .085, .121], [0, 1.135, -2.62, .25, .294],
    [0, 1.173, -.54, .579, .652], [0, 1.226, .772, .665, .696], [0, 1.242, 2.267, .541, .519]], paint);
  put(c, hull, "Canopy", oval(c, [0, 1.656, -.447], [.42, .58, 1.118]), glass);
  put(c, hull, "Fin", oval(c, [0, 1.429, -3.087], [.106, .968, .613]), paint);
  for (const d of [-1, 1]) {
    const wing = part(c, "Wing_" + (d > 0 ? "L" : "R"));
    tube(wing, "Wing" + d, [[0, 1.044, .44, .18, 1.206], [d * 1.729, 1.09, .2, .135, .998],
      [d * 4.14, 1.246, -.132, .078, .601], [d * 4.493, 1.28, -.21, .025, .172]], paint, .82, [0, 1, 0]);
    put(c, hull, "Elevator" + d, oval(c, [d * .717, 1.029, -2.896], [1.046, .092, .59]), paint);
    rod(hull, "Strut" + d, [[d * .713, 1.031, .4], [d * 1.239, .311, .638]], .075, chrome);
    const wheel = part(c, "Wheel_F" + (d > 0 ? "L" : "R"), [d * 1.239, .311, .638]);
    disc(wheel, "Tyre" + d, [0, 0, 0], .311, .186, dark);
    disc(wheel, "Hub" + d, [0, 0, 0], .166, .226, chrome);
  }
  const spinner = part(c, "Propeller", [0, 1.242, 2.284]);
  tube(spinner, "Spinner", [[0, 0, -.083, .486, .486], [0, 0, .162, .32, .32], [0, 0, .392, .077, .077]], gold);
  for (let i = 0; i < 3; i++) {
    const blade = oval(c, [0, .663, .113], [.119, .541, .052]);
    put(c, spinner, "Blade" + i, blade.rotateZ(i * Math.PI * 2 / 3), dark);
  }
}

function lantern(c) {
  const { dark, gold, light, rod, ring, detailed } = c;
  const body = part(c, "Lantern"), handle = part(c, "Bail", [0, 1.051, 0]);
  function lathe(name, rows, mat, sides) {
    put(c, body, name, loftClosed(c, rows.map(([y, r]) => [0, y, 0, r, r]), sides), mat);
  }
  lathe("Pedestal", [[0, .29], [.046, .325], [.114, .309], [.173, .208], [.23, .261]], dark, 12);
  lathe("LowerBead", [[.174, .246], [.208, .287], [.245, .268]], gold, 24);
  lathe("Prism", [[.221, .218], [.364, .251], [.691, .251], [.784, .203]], light, 8);
  lathe("Filigree", [[.749, .246], [.81, .338], [.839, .335], [.951, .148], [.987, .079], [1.082, .054]], dark, 12);
  lathe("Rim", [[.773, .281], [.805, .348], [.821, .338]], gold, 24);
  for (let i = 0; i < 8; i++) {
    const point = (r, y, turn = 0) => [Math.sin(i * Math.PI / 4 + turn) * r, y, Math.cos(i * Math.PI / 4 + turn) * r];
    rod(body, "Reed" + i, [point(.238, .194), point(.279, .422), point(.27, .663), point(.231, .795)], .019, gold);
    if (detailed) rod(body, "Arch" + i, [point(.266, .57), point(.256, .708, .39), point(.266, .57, .785)], .012, dark);
  }
  ring(handle, "Handle", [0, .149, 0], .154, .019, gold);
}

function displayRack(c) {
  const { panel, dark, paint, gold, tube } = c;
  const base = part(c, "Display");
  panel(base, "Foot", [0, .049, 0], [1.194, .098, .441], dark);
  panel(base, "Inlay", [0, .103, 0], [1.087, .031, .366], gold);
  for (const d of [-1, 1]) {
    panel(base, "Upright" + d, [.418 * d, .382, -.068], [.128, .562, .103], dark);
    for (const h of [.24, .51]) panel(base, "Cradle" + d + h, [d * .418, h, .011], [.134, .076, .267], gold);
  }
  for (const [i, h] of [.303, .573].entries()) {
    const item = part(c, "Exhibit_" + i);
    tube(item, "Lacquer" + i, [[-.971, h + .079, .061, .034, .031], [-.627, h + .027, .061, .056, .039],
      [0, h, .061, .052, .041], [.827, h + .016, .061, .046, .039]], i ? paint : dark, .81, [0, 1, 0]);
    for (let j = 0; j < 6; j++) panel(item, "Binding" + i + "_" + j, [.534 + .046 * j, h + .013, .061], [.021, .102, .086], gold, .61);
  }
}
