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
    put(c, group, name, loftRibbon(c, path.map(v => [...v, radius, radius]), axis, c.detailed ? 12 : 8), mat);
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
  const { detailed, paint, dark, glass, chrome, gold, red, light, panel, rod, tube, disc, ring } = c;
  const body = part(c, "Monocoque");
  const profile = [[-2.27, .53, .65, .16], [-2.17, .515, .89, .26], [-1.83, .49, 1, .321],
    [-1.38, .49, 1.023, .348], [-.96, .453, .96, .318], [-.48, .409, .915, .294],
    [.08, .414, .91, .294], [.74, .427, .945, .283], [1.31, .45, 1, .34], [1.71, .411, .961, .284],
    [2.067, .335, .895, .204], [2.26, .289, .683, .127], [2.31, .281, .413, .071]];
  const sections = profile.map(([z, y, w, depth]) => [0, y, z, w, depth]);
  const hull = loftClosed(c, smoothRows(sections, detailed ? 7 : 3), detailed ? 72 : 36, {
    across: [1, 0, 0], power: .58, warp(p, a, t, row) {
      const ratio = Math.abs(p.x / row[3]), top = Math.max(0, -Math.cos(a));
      const arch = Math.exp(-(((Math.abs(p.z) - 1.39) / .59) ** 2));
      p.y += top * (.16 * Math.exp(-(((ratio - .78) / .2) ** 2)) * arch - .071 * t * (1 - ratio));
      p.x *= 1 - .05 * Math.exp(-((p.z / .71) ** 2)) * Math.sin(2 * Math.PI * t) ** 2;
    }
  });
  put(c, body, "Coachwork", hull, paint);
  tube(body, "Greenhouse", [[0, .69, -1.55, .52, .083], [0, .805, -.96, .736, .22],
    [0, .875, -.52, .745, .314], [0, .881, .03, .726, .303], [0, .749, .596, .754, .17],
    [0, .657, .91, .67, .052]], glass, .74);
  tube(body, "RoofSkin", [[0, 1.039, -1, .41, .032], [0, 1.165, -.56, .536, .054],
    [0, 1.164, .015, .53, .049], [0, 1.09, .238, .428, .025]], paint, .55);
  panel(body, "Splitter", [0, .179, 1.981], [1.79, .076, .595], dark);
  panel(body, "Intake", [0, .307, 2.242], [1.21, .198, .13], dark, .54);
  panel(body, "Diffuser", [0, .273, -2.125], [1.73, .19, .37], dark);
  panel(body, "RearBar", [0, .566, -2.258], [1.53, .061, .085], red);
  for (const d of [-1, 1]) {
    const tag = d > 0 ? "L" : "R";
    const door = part(c, "Door_" + tag, [d * .834, .532, .72]);
    tube(door, "DoorSkin" + tag, [[d * .063, -.036, -1.477, .04, .12], [d * .039, -.071, -1.14, .062, .216],
      [d * .046, -.069, -.42, .066, .233], [d * .046, -.01, 0, .056, .126]], paint, .71);
    panel(door, "FlushPull" + tag, [d * .093, .051, -1.18], [.032, .037, .218], chrome);
    rod(door, "MirrorArm" + tag, [[0, .052, -.23], [d * .13, .232, -.302]], .038, dark);
    put(c, door, "Mirror" + tag, oval(c, [d * .181, .234, -.313], [.145, .065, .093]), paint);
    rod(body, "RoofRail" + tag, [[d * .687, .756, -1.319], [d * .551, 1.113, -.68],
      [d * .531, 1.132, .076], [d * .71, .68, .853]], .045, paint);
    rod(body, "Sill" + tag, [[d * .91, .24, -.99], [d * .911, .184, 0], [d * .954, .247, .984]], .064, dark);
    tube(body, "Headlamp" + tag, [[d * .78, .685, 1.589, .058, .038], [d * .737, .606, 1.87, .141, .049],
      [d * .592, .477, 2.143, .094, .036]], dark, .68);
    rod(body, "RunningLight" + tag, [[d * .796, .703, 1.678], [d * .802, .62, 1.875],
      [d * .653, .499, 2.116], [d * .524, .493, 2.132]], .019, light);
    tube(body, "Tailpipe" + tag, [[d * .58, .265, -2.35, .108, .067], [d * .58, .27, -2.15, .113, .074]], chrome);
    if (detailed) {
      for (let i = 0; i < 5; i++) {
        panel(body, "Vane" + tag + i, [d * (.063 + .109 * i), .291, 2.308], [.026, .16, .046], chrome);
        panel(body, "Strake" + tag + i, [d * (.1 + .112 * i), .183, -2.13], [.033, .132, .417], dark);
      }
      rod(body, "BonnetCrease" + tag, [[d * .49, .69, .839], [d * .421, .742, 1.329], [d * .317, .466, 2.104]], .017, gold);
    }
    for (const front of [true, false]) {
      const code = (front ? "F" : "R") + tag, z = front ? 1.389 : -1.404;
      const wheel = part(c, "Wheel_" + code, [d * .968, .376, z]);
      disc(wheel, "Tyre" + code, [0, 0, 0], .376, .296, dark);
      disc(wheel, "Rim" + code, [d * .136, 0, 0], .292, .058, chrome);
      disc(wheel, "Rotor" + code, [d * .16, 0, 0], .241, .03, dark);
      ring(wheel, "Lip" + code, [d * .163, 0, 0], .26, .016, gold, Math.PI / 2);
      disc(wheel, "Hub" + code, [d * .175, 0, 0], .082, .065, gold);
      for (let j = 0; j < (detailed ? 10 : 5); j++) {
        const a = Math.PI * 2 * j / (detailed ? 10 : 5);
        const point = (r, b) => [d * .181, Math.cos(b) * r, Math.sin(b) * r];
        rod(wheel, "Spoke" + code + j, [point(.047, a), point(.147, a + .32), point(.267, a + .37)], .019, chrome);
      }
    }
  }
  const steering = part(c, "Steering", [.342, .838, .267]);
  ring(steering, "Rim", [0, 0, 0], .15, .022, dark);
  rod(steering, "Column", [[0, 0, 0], [0, -.169, .31]], .038, chrome);
  rod(steering, "Yoke", [[-.15, 0, 0], [0, 0, 0], [.15, 0, 0]], .024, gold, [0, 1, 0]);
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
