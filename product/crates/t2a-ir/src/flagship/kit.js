function buildFlagshipAsset(THREE, spec, detailed) {
  const scene = new THREE.Scene(), assembly = new THREE.Group();
  assembly.name = "T2A_Assembly";
  scene.add(assembly);
  let state = spec.seed ?? 1337;
  const rand = () => (state = (Math.imul(state, 1664525) + 1013904223) >>> 0) / 4294967296;
  const palette = { primary: "#364679", secondary: "#f7f3ee", accent: "#cf3540", skin: "#ffdfd5",
    hair: "#c63c34", hair_root: "#731e2b", eye: "#ec3935", outline: "#291524", ...spec.palette };
  if (spec.world_variant === "winter") palette.secondary = "#d8f2ff";
  if (spec.world_variant === "gilded") palette.accent = "#ffcb61";
  if (spec.world_variant === "overgrown") palette.primary = "#426349";
  const shading = { anime_face_normals: .86, outline_width: .0011, lighting_mood: "studio", ...spec.shading };
  const mood = { studio: ["#fff5ef", "#cce1ff"], sunset: ["#ff995f", "#776fc4"], daylight: ["#fffde5", "#a3d4ff"],
    night: ["#87b2fa", "#41528d"], neon_rim: ["#ff5cd1", "#53ecff"] }[shading.lighting_mood];
  assembly.userData.t2aLighting = { mood: shading.lighting_mood, key: mood[0], rim: mood[1] };
  assembly.userData.three2assetStudio = "asset";
  const c = { T: THREE, spec, assembly, detailed, rand, palette, shading, unit: 1,
    anime: spec.art_style === "anime", materials: new Map(), textures: new Map() };
  buildFlagshipCategory(c);
  scene.updateMatrixWorld(true);
  if (c.bones) {
    const skeleton = new THREE.Skeleton(c.bones);
    assembly.traverse(node => {
      if (node.isSkinnedMesh) node.bind(skeleton, node.matrixWorld);
    });
    skeleton.update();
  }
  return scene;
}

function part(c, name, pivot = [0, 0, 0]) {
  const group = new c.T.Group();
  group.name = "T2A_Part_" + name;
  group.position.fromArray(pivot).multiplyScalar(c.unit);
  c.assembly.add(group);
  return group;
}

function saturate(x) {
  return Math.max(0, Math.min(1, x));
}

function ease(x) {
  const u = saturate(x);
  return u * u * (3 - 2 * u);
}

function dataMap(c, data, size, name, color) {
  const texture = new c.T.DataTexture(data, size, size);
  texture.name = name;
  texture.wrapS = texture.wrapT = c.T.RepeatWrapping;
  texture.magFilter = c.T.LinearFilter;
  texture.minFilter = c.T.LinearMipmapLinearFilter;
  texture.generateMipmaps = true;
  if (color) texture.colorSpace = c.T.SRGBColorSpace;
  texture.needsUpdate = true;
  return texture;
}

function irisMap(c) {
  const size = c.detailed ? 512 : 128, rgba = new Uint8Array(size * size * 4);
  const color = new c.T.Color(c.palette.eye).convertLinearToSRGB().toArray();
  for (let i = 0; i < size * size; i++) {
    const x = (i % size + .5) / size * 2 - 1, y = (Math.floor(i / size) + .5) / size * 2 - 1;
    const r = Math.hypot(x, y), angle = Math.atan2(y, x);
    const fibers = .09 * Math.sin(91 * angle + 4 * r) + .054 * Math.sin(206 * angle - 7 * r);
    const upper = ease((y + .32) * 1.45), lower = ease((-y - .08) * 1.8);
    const crescent = lower * ease((r - .43) * 8) * ease((.9 - r) * 12);
    const glow = .9 - .62 * upper + .17 * lower + fibers * (c.anime ? .4 : 1);
    const mask = ease((r - (c.anime ? .34 : .38)) * 26) * ease((.97 - r) * 9);
    const spark = ease((.185 - Math.hypot(x + .34, y - .43)) * 30) + ease((.087 - Math.hypot(x - .49, y + .32)) * 39);
    for (let k = 0; k < 3; k++) {
      const light = color[k] * glow + (c.anime ? .42 : .15) * crescent * [1, .84, .62][k];
      rgba[i * 4 + k] = 255 * saturate(.045 + .024 * k + light * mask + spark);
    }
    rgba[i * 4 + 3] = 255;
  }
  return dataMap(c, rgba, size, "Iris", true);
}

function silkMap(c) {
  const size = c.detailed ? 256 : 128, data = new Uint8Array(size * size * 4);
  for (let i = 0; i < size * size; i++) {
    const u = (i % size) / size * Math.PI * 2, v = Math.floor(i / size) / size;
    const strand = .012 * Math.cos(19 * u + 3 * v) + .016 * Math.sin(9 * u + 6 * v);
    const band = Math.abs(v - .71 - .009 * Math.sin(u * 3) - strand * .36);
    const shine = c.anime ? .205 * ease((.037 - band) * 85) + .052 * ease((.075 - band) * 25) : .065 * ease((.13 - band) * 8);
    const val = 255 * saturate(.74 + strand + shine);
    data.set([val, val, val, 255], 4 * i);
  }
  return dataMap(c, data, size, "Silk", true);
}

function reliefMaps(c, type) {
  if (c.textures.has(type)) return c.textures.get(type);
  const n = c.detailed ? 256 : 64, count = n * n, tau = 2 * Math.PI;
  const height = new Float32Array(count), color = new Uint8Array(count * 4);
  const orm = new Uint8Array(count * 4), normal = new Uint8Array(count * 4);
  const metal = type === "metal", worn = c.spec.world_variant === "weathered";
  const textile = ["fabric", "denim", "felt"].includes(type), felt = type === "felt";
  let seed = c.spec.seed ?? 1337;
  for (let i = 0; i < count; i++) {
    const x = i % n / n, y = Math.floor(i / n) / n;
    const a = x * tau, b = y * tau, u = Math.sin(a * 24), v = Math.cos(b * 24);
    const grain = ((seed = (Math.imul(seed, 22695477) + 1) >>> 0) / 4294967296 - .5);
    const veins = Math.sin(3 * a + 2 * b + 2 * Math.cos(4 * b)) * Math.cos(a - 5 * b);
    const h = felt ? grain * .14 : type === "fabric" ? .055 * u * v + .05 * grain :
      type === "wet" || type === "mortar" ? .18 * veins + .37 * grain :
      type === "stone" ? .37 * veins + grain * .55 + u * v * .11 :
      type === "leather" ? grain * .5 - .25 * Math.abs(u * v) :
      type === "denim" ? .075 * Math.sin(20 * (a + b)) + .05 * u * v + .085 * grain :
      metal ? .1 * grain + .09 * v : .22 * (u * v) + .17 * grain;
    height[i] = h;
    const plaid = type === "plaid" ? (.7 + .25 * (Math.sin(4 * a) > 0) - .25 * (Math.sin(4 * b) < 0)) : 1;
    const value = saturate((.91 + .26 * h - (worn ? .17 * (1 + veins) : 0)) * plaid);
    color.set([255 * value, 255 * value, 255 * value, 255], i * 4);
    const rough = textile || type === "mortar" ? 254 : type === "wet" ? 76 + 178 * ease((Math.hypot(x - .5, y - .5) - .22) * 4) :
      (metal ? 80 : type === "leather" ? 201 : 197) + 44 * h;
    orm.set([Math.min(255, 238 + 22 * h), rough, metal ? 225 : 0, 255], i * 4);
  }
  for (let i = 0; i < count; i++) {
    const x = i % n, row = i - x;
    const dx = height[row + (x + n - 1) % n] - height[row + (x + 1) % n];
    const dy = height[(i + count - n) % count] - height[(i + n) % count], k = 127 / Math.hypot(dx, dy, 1);
    normal.set([128 + dx * k, 128 + dy * k, 128 + k, 255], i * 4);
  }
  const combined = dataMap(c, orm, n, type + "_ORM", false);
  const result = { map: dataMap(c, color, n, type + "_Albedo", true), normalMap: dataMap(c, normal, n, type + "_Normal", false),
    roughnessMap: combined, metalnessMap: combined, aoMap: combined };
  c.textures.set(type, result);
  return result;
}

function finish(c, color, type = "matte") {
  const key = type + ":" + color;
  if (c.materials.has(key)) return c.materials.get(key);
  const physical = type === "hair" || type === "paint";
  const surface = physical ? new c.T.MeshPhysicalMaterial() : new c.T.MeshStandardMaterial();
  surface.color.set(color);
  surface.name = type + color;
  surface.roughness = type === "skin" ? .71 : .75;
  if (type === "skin") surface.vertexColors = true;
  if (["fabric", "denim", "plaid", "stone", "leather", "metal", "felt", "wet", "mortar"].includes(type)) {
    Object.assign(surface, reliefMaps(c, type));
    surface.metalness = type === "metal" ? 1 : 0;
    surface.roughness = ({ fabric: .8, denim: .83, felt: .88, mortar: .88, wet: .74 })[type] ?? 1;
    surface.normalScale.setScalar(({ fabric: .16, denim: .19, felt: .1, leather: .14, wet: .24 })[type] ?? .34);
  }
  if (type === "iris") {
    surface.map = irisMap(c);
    surface.roughness = .24;
  }
  if (type === "hair") {
    surface.vertexColors = true;
    surface.map = silkMap(c);
    surface.anisotropy = .18;
    surface.anisotropyRotation = Math.PI / 2;
    surface.roughness = .52;
    surface.sheen = .12;
    surface.sheenColor.set(c.palette.hair);
  }
  if (type === "paint") {
    surface.clearcoat = .9;
    surface.clearcoatRoughness = .2;
    surface.roughness = .25;
    surface.metalness = .32;
  }
  if (type === "glow") surface.emissive.set(color).multiplyScalar(1.6);
  if (c.anime) {
    surface.userData.vrmMtoon = { specVersion: "1.0", shadingShiftFactor: -.08, shadingToonyFactor: .92,
      shadeColorFactor: surface.color.clone().multiplyScalar(.64).toArray(), outlineWidthMode: "worldCoordinates",
      outlineWidthFactor: c.shading.outline_width, outlineColorFactor: new c.T.Color(c.palette.outline).toArray() };
  }
  c.materials.set(key, surface);
  return surface;
}

function smoothRows(rows, steps) {
  const result = [];
  for (let i = 0; i < rows.length - 1; i++) {
    const a = rows[Math.max(0, i - 1)], b = rows[i], d = rows[i + 1], e = rows[Math.min(rows.length - 1, i + 2)];
    for (let k = 0; k < steps; k++) {
      const t = k / steps;
      result.push(b.map((x, j) => {
        const y = d[j], delta = y - x;
        const slope = z => delta * z <= 0 ? 0 : 2 * z * delta / (z + delta);
        return x + delta * ease(t) + t * (1 - t) * ((1 - t) * slope(x - a[j]) - t * slope(e[j] - y));
      }));
    }
  }
  return [...result, rows[rows.length - 1]];
}

function loftClosed(c, rows, sides, options = {}) {
  const { T, unit } = c, last = rows.length - 1;
  const points = [], uv = [], tris = [], weld = [], stride = sides + 1;
  let across = options.across && new T.Vector3(...options.across);
  for (let i = 0; i <= last; i++) {
    const row = rows[i], t = i / last;
    let depth;
    if (across) {
      const tangent = new T.Vector3(...rows[Math.min(last, i + 1)]).sub(new T.Vector3(...rows[Math.max(0, i - 1)])).normalize();
      across.addScaledVector(tangent, -across.dot(tangent));
      if (across.lengthSq() < 1e-8) {
        if (Math.abs(tangent.y) > .95) across.set(0, 0, 1).cross(tangent);
        else across.set(0, 1, 0).cross(tangent);
      }
      across.normalize();
      depth = across.clone().cross(tangent);
    }
    const power = options.power ?? 1;
    const shape = val => Math.sign(val) * Math.pow(Math.abs(val) < 1e-9 ? 0 : Math.abs(val), power);
    for (let j = 0; j <= sides; j++) {
      const angle = 2 * Math.PI * (j % sides) / sides;
      const x = shape(Math.sin(angle)) * row[3], z = shape(Math.cos(angle)) * row[4];
      const p = new T.Vector3(...row);
      if (across) p.addScaledVector(across, x).addScaledVector(depth, z);
      else { p.x += x; p.z += z; }
      if (options.warp) options.warp(p, angle, t, row);
      points.push(...p.multiplyScalar(unit).toArray());
      uv.push(j / sides, .23 + t * .77);
      const id = i * stride + j;
      weld.push(j === sides ? id - sides : id);
      if (!i || !j) continue;
      if (options.cut && options.cut((rows[i - 1][1] + row[1]) * .5, (j - .5) / sides)) continue;
      tris.push(id - stride - 1, id - stride, id, id - stride - 1, id, id - 1);
    }
  }
  if (options.shell) {
    const inner = weld.length, exterior = tris.length;
    for (let i = 0; i < inner; i++) {
      const row = rows[Math.floor(i / stride)];
      const center = new T.Vector3(...row).multiplyScalar(unit), p = new T.Vector3().fromArray(points, i * 3);
      const shrink = options.shell * unit / p.distanceTo(center);
      points.push(...p.lerp(center, shrink).toArray());
      weld.push(inner + weld[i]);
      uv[i * 2 + 1] = .28 + (uv[i * 2 + 1] - .23) * .93;
      uv.push(1 - uv[i * 2], .21 - .2 * (uv[i * 2 + 1] - .28));
    }
    for (let i = 0; i < exterior; i += 3) tris.push(inner + tris[i], inner + tris[i + 2], inner + tris[i + 1]);
    const edges = new Map();
    for (let i = 0; i < exterior; i++) {
      const a = weld[tris[i]], b = weld[tris[i % 3 === 2 ? i - 2 : i + 1]];
      if (!edges.delete(b * inner + a)) edges.set(a * inner + b, [a, b]);
    }
    let k = 0;
    for (const [a, b] of edges.values()) {
      const base = weld.length;
      for (const id of [a, b, a + inner, b + inner]) {
        points.push(...points.slice(id * 3, id * 3 + 3));
        weld.push(id);
        uv.push((k + (id % inner === a ? .025 : .975)) / edges.size, id < inner ? .268 : .222);
      }
      tris.push(base + 1, base, base + 2, base + 1, base + 2, base + 3);
      k++;
    }
  } else for (const end of [0, last]) {
    const base = points.length / 3, center = new T.Vector3(), u = end ? .75 : .25;
    for (let j = 0; j < sides; j++) {
      const id = end * stride + j, angle = 2 * Math.PI * j / sides;
      const p = new T.Vector3().fromArray(points, id * 3);
      center.add(p);
      points.push(...p.toArray());
      weld.push(id);
      uv.push(u + .1 * Math.sin(angle), .11 + (end ? -1 : 1) * .1 * Math.cos(angle));
      const a = base + j, b = base + (j + 1) % sides;
      if (!options.strip) tris.push(base + sides, end ? a : b, end ? b : a);
    }
    if (options.strip) {
      const face = (a, b, d) => tris.push(base + a, base + (end ? b : d), base + (end ? d : b));
      for (let j = 0; j < sides / 2; j++) {
        const k = (sides - j) % sides, l = sides - j - 1;
        if (j) face(k, j, j + 1);
        if (j + 1 < sides / 2) face(k, j + 1, l);
      }
      continue;
    }
    points.push(...center.divideScalar(sides).toArray());
    uv.push(u, .11);
    weld.push(base + sides);
  }
  const g = new T.BufferGeometry();
  g.setAttribute("position", new T.Float32BufferAttribute(points, 3));
  g.setAttribute("uv", new T.Float32BufferAttribute(uv, 2));
  g.setIndex(tris);
  g.computeVertexNormals();
  const normals = g.attributes.normal;
  for (let i = 0; i < (last + 1) * (options.shell ? 2 : 1); i++) {
    const first = i * stride, other = first + sides;
    const n = new T.Vector3().fromBufferAttribute(normals, first).add(new T.Vector3().fromBufferAttribute(normals, other)).normalize();
    for (const id of [first, other]) normals.setXYZ(id, n.x, n.y, n.z);
  }
  g.userData.weld = weld;
  return g;
}

function loftRibbon(c, rows, across = [1, 0, 0], sides = c.bones ? 6 : 8, steps = c.bones ? (c.detailed ? 2 : 1) : (c.detailed ? 4 : 2), shell = 0) {
  return loftClosed(c, smoothRows(rows, steps), sides, { across, shell });
}

function applyAnimeFaceNormals(c, geometry, center, radii) {
  const { position, normal } = geometry.attributes;
  const ellipsoid = new c.T.Vector3(), v = new c.T.Vector3();
  for (let i = 0; i < position.count; i++) {
    ellipsoid.fromBufferAttribute(position, i).divideScalar(c.unit).sub(center);
    ellipsoid.divide(radii).divide(radii).normalize();
    v.fromBufferAttribute(normal, i).lerp(ellipsoid, 1 - (1 - c.shading.anime_face_normals) ** 2).normalize();
    normal.setXYZ(i, v.x, v.y, v.z);
  }
}

function outlineMat(c, color) {
  const key = "ink:" + color;
  if (!c.materials.has(key)) {
    const ink = new c.T.MeshBasicMaterial({ color, side: c.T.FrontSide });
    ink.name = key;
    c.materials.set(key, ink);
  }
  return c.materials.get(key);
}

function addOutlineMesh(c, mesh, width) {
  if (!c.anime || !c.shading.outline_width || !width) return;
  const g = mesh.geometry.clone(), { position, normal } = g.attributes;
  const offset = Math.min(c.shading.outline_width, width * c.unit);
  const point = new c.T.Vector3(), direction = new c.T.Vector3();
  for (let i = 0; i < position.count; i++) {
    direction.fromBufferAttribute(normal, g.userData.weld[i]);
    point.fromBufferAttribute(position, i).addScaledVector(direction, offset);
    position.setXYZ(i, point.x, point.y, point.z);
  }
  const indices = g.index.array;
  for (let i = 0; i < indices.length; i += 3) {
    const b = indices[i + 1];
    indices[i + 1] = indices[i + 2];
    indices[i + 2] = b;
  }
  for (let i = 0; i < normal.array.length; i++) normal.array[i] *= -1;
  const material = outlineMat(c, c.palette.outline);
  const hull = mesh.isSkinnedMesh ? new c.T.SkinnedMesh(g, material) : new c.T.Mesh(g, material);
  hull.name = mesh.name + "_Contour";
  hull.userData.t2aOutline = true;
  mesh.parent.add(hull);
}

function put(c, group, name, g, material, weights, ink = 0) {
  if (material.vertexColors && !g.attributes.color) {
    g.setAttribute("color", new c.T.Float32BufferAttribute(new Float32Array(g.attributes.position.count * 3).fill(1), 3));
  }
  const mesh = weights ? new c.T.SkinnedMesh(g, material) : new c.T.Mesh(g, material);
  if (weights) c.skin(g, weights);
  mesh.name = name;
  mesh.castShadow = mesh.receiveShadow = true;
  group.add(mesh);
  addOutlineMesh(c, mesh, ink);
  return mesh;
}

function oval(c, center, radii, sides = c.bones ? (c.detailed ? 12 : 8) : (c.detailed ? 20 : 12), options = {}) {
  const rings = Math.max(6, Math.floor(sides * .55));
  const rows = Array.from({ length: rings + 1 }, (_, i) => {
    const a = (i / rings - .5) * 2.94;
    return [center[0], center[1] + Math.sin(a) * radii[1], center[2], Math.cos(a) * radii[0], Math.cos(a) * radii[2]];
  });
  return loftClosed(c, rows, sides, options);
}

function bevel(c, center, size, power = .18, sides = c.detailed ? 16 : 8) {
  const [x, y, z] = center, [w, h, d] = size.map(v => v * .5);
  const b = Math.min(w, h, d) * .18;
  return loftClosed(c, [[x, y - h, z, w - b, d - b], [x, y - h + b, z, w, d],
    [x, y + h - b, z, w, d], [x, y + h, z, w - b, d - b]], sides, { power });
}
