use std::collections::{BTreeMap, HashMap, HashSet};
use glam::Vec3;
use t2a_types::{
    ColliderShapeKind, JiggleZoneSpec, NedoClothSpec, NedoFabricPreset, SpringBoneChain,
    SpringChainKind, SpringJointSpec, TinyNedoBendPair, TinyNedoCollider, TinyNedoWebGpuPayload,
};
#[derive(Debug, Clone, PartialEq)]
pub struct BodyCollider { pub name: String, pub shape: ColliderShapeKind, pub point_a: Vec3, pub point_b: Vec3, pub radius: f32 }
impl BodyCollider {
    pub fn sphere(name: impl Into<String>, center: [f32; 3], radius: f32) -> Self {
        let p = Vec3::from_array(center);
        Self { name: name.into(), shape: ColliderShapeKind::Sphere, point_a: p, point_b: p, radius: radius.max(1e-4) }
    }
    pub fn capsule(name: impl Into<String>, start: [f32; 3], end: [f32; 3], radius: f32) -> Self {
        Self { name: name.into(), shape: ColliderShapeKind::Capsule, point_a: Vec3::from_array(start), point_b: Vec3::from_array(end), radius: radius.max(1e-4) }
    }
    pub fn signed_distance_and_normal(&self, p: Vec3) -> (f32, Vec3) {
        let ab = if self.shape == ColliderShapeKind::Capsule { self.point_b - self.point_a } else { Vec3::ZERO };
        let rel = p - self.point_a;
        let delta = rel - ab * (rel.dot(ab) / ab.length_squared().max(1e-12)).clamp(0., 1.);
        let normal = if delta.length_squared() > 1e-14 { delta.normalize() } else { ab.try_normalize().map_or(Vec3::Y, |v| v.any_orthonormal_vector()) };
        (delta.length() - self.radius, normal)
    }
    pub fn project_out(&self, p: Vec3, clearance: f32) -> (Vec3, bool) {
        let (sdf, n) = self.signed_distance_and_normal(p);
        if sdf < clearance { (p + n * (clearance - sdf), true) } else { (p, false) }
    }
    pub fn to_tiny_nedo(&self) -> TinyNedoCollider {
        TinyNedoCollider { name: self.name.clone(), shape: self.shape, point_a: self.point_a.to_array(), point_b: self.point_b.to_array(), radius: self.radius }
    }
}
fn clear(p: Vec3, radius: f32, colliders: &[BodyCollider]) -> bool {
    colliders.iter().all(|c| c.signed_distance_and_normal(p).0 >= radius)
}
fn project_all_colliders(p: &mut Vec3, radius: f32, colliders: &[BodyCollider]) -> bool {
    let start = *p;
    for c in colliders.iter().chain(colliders.iter().rev()) {
        *p = c.project_out(*p, radius + 1e-6).0;
    }
    if !clear(*p, radius, colliders) {
        let mut best = f32::INFINITY;
        for axis in [Vec3::X, Vec3::Y, Vec3::Z, -Vec3::X, -Vec3::Y, -Vec3::Z] {
            let mut d = radius.max(1e-4);
            while d < best && !clear(start + axis * d, radius, colliders) { d *= 2.; }
            if d < best { best = d; *p = start + axis * d; }
        }
    }
    *p != start
}
#[derive(Debug, Clone)]
pub struct SeamWeldMap { pub particle_positions: Vec<Vec3>, pub vertex_to_particle: Vec<u32>, pub particle_to_vertices: Vec<Vec<u32>>, pub welded_seams: Vec<[u32; 2]>, pub particle_triangles: Vec<[u32; 3]> }
fn dsu_find(parent: &mut [u32], mut x: u32) -> u32 {
    while parent[x as usize] != x { parent[x as usize] = parent[parent[x as usize] as usize]; x = parent[x as usize]; }
    x
}
fn dsu_union(parent: &mut [u32], a: u32, b: u32) {
    let (ra, rb) = (dsu_find(parent, a), dsu_find(parent, b));
    parent[ra.max(rb) as usize] = ra.min(rb);
}
pub fn weld_seams(positions: &[[f32; 3]], indices: &[u32], explicit_seams: &[[u32; 2]], weld_epsilon: f32) -> SeamWeldMap {
    let n = positions.len();
    let mut parent: Vec<u32> = (0..n as u32).collect();
    for &[a, b] in explicit_seams {
        if (a as usize) < n && (b as usize) < n { dsu_union(&mut parent, a, b); }
    }
    if weld_epsilon > 0.0 && n > 1 {
        let (eps_sq, inv_cell) = (weld_epsilon * weld_epsilon, 1.0 / (weld_epsilon * 4.0).max(1e-6));
        let mut buckets: HashMap<(i64, i64, i64), Vec<u32>> = HashMap::with_capacity(n);
        for (i, pos) in positions.iter().enumerate() {
            let p = Vec3::from_array(*pos);
            let (cx, cy, cz) = ((p.x * inv_cell).floor() as i64, (p.y * inv_cell).floor() as i64, (p.z * inv_cell).floor() as i64);
            for dx in -1..=1 { for dy in -1..=1 { for dz in -1..=1 {
                if let Some(list) = buckets.get(&(cx + dx, cy + dy, cz + dz)) {
                    for &other in list {
                        if (p - Vec3::from_array(positions[other as usize])).length_squared() <= eps_sq { dsu_union(&mut parent, other, i as u32); }
                    }
                }
            }}}
            buckets.entry((cx, cy, cz)).or_default().push(i as u32);
        }
    }
    let mut ids = HashMap::new();
    let vertex_to_particle: Vec<_> = (0..n as u32).map(|i| {
        let next = ids.len() as u32;
        *ids.entry(dsu_find(&mut parent, i)).or_insert(next)
    }).collect();
    let mut particle_to_vertices = vec![Vec::new(); ids.len()];
    for (i, &pid) in vertex_to_particle.iter().enumerate() { particle_to_vertices[pid as usize].push(i as u32); }
    let particle_positions = particle_to_vertices.iter().map(|vs| vs.iter().map(|&v| Vec3::from(positions[v as usize])).sum::<Vec3>() / vs.len() as f32).collect();
    let welded_seams = particle_to_vertices.iter().flat_map(|vs| vs.iter().skip(1).map(|&v| [vs[0], v])).collect();
    let particle_triangles = indices.as_chunks::<3>().0.iter().filter_map(|t| {
        let (pa, pb, pc) = (*vertex_to_particle.get(t[0] as usize)?, *vertex_to_particle.get(t[1] as usize)?, *vertex_to_particle.get(t[2] as usize)?);
        (pa != pb && pb != pc && pc != pa).then_some([pa, pb, pc])
    }).collect();
    SeamWeldMap { particle_positions, vertex_to_particle, particle_to_vertices, welded_seams, particle_triangles }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NedoStepMetrics { pub max_penetration_m: f32, pub penetrating_vertices: usize, pub max_penetrating_vertices: usize, pub mean_stretch_error: f32, pub max_velocity: f32, pub all_finite: bool }
fn dihedral_angle(e0: Vec3, e1: Vec3, w0: Vec3, w1: Vec3) -> (f32, Vec3, Vec3) {
    let e = e1 - e0;
    let e_len = e.length();
    if e_len <= 1e-7 { return (0.0, Vec3::ZERO, Vec3::ZERO); }
    let (n1_raw, n2_raw) = (e.cross(w0 - e0), (w1 - e0).cross(e));
    let (l1, l2) = (n1_raw.length(), n2_raw.length());
    if l1 <= 1e-8 || l2 <= 1e-8 { return (0.0, Vec3::ZERO, Vec3::ZERO); }
    let (n1, n2) = (n1_raw / l1, n2_raw / l2);
    (n1.cross(n2).dot(e / e_len).atan2(n1.dot(n2).clamp(-1.0, 1.0)), n1, n2)
}
fn centroid(x: &[Vec3], sample: &[u32]) -> Vec3 {
    sample.iter().map(|&i| x[i as usize]).sum::<Vec3>() / sample.len() as f32
}
pub struct NedoClothSolver {
    pub mesh_name: String, pub fabric: NedoFabricPreset, pub clearance_m: f32, pub iterations: u32,
    pub weld: SeamWeldMap, pub rest_positions: Vec<Vec3>, pub positions: Vec<Vec3>, pub velocities: Vec<Vec3>,
    pub pin_mask: Vec<bool>, pub pins: Vec<u32>, masses: Vec<f32>,
    stretch_edges: Vec<[u32; 2]>, rest_edge_lengths: Vec<f32>, bend_pairs: Vec<TinyNedoBendPair>,
}
impl NedoClothSolver {
    pub fn new(positions: &[[f32; 3]], indices: &[u32], spec: &NedoClothSpec, weld_epsilon: f32) -> Self {
        let weld = weld_seams(positions, indices, &spec.seams, weld_epsilon);
        let pcount = weld.particle_positions.len();
        let weight = spec.fabric.params()[0];
        let mut masses = vec![1e-3f32; pcount];
        let mut edge_wings: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
        for &[a, b, c] in &weld.particle_triangles {
            let (pa, pb, pc) = (weld.particle_positions[a as usize], weld.particle_positions[b as usize], weld.particle_positions[c as usize]);
            let tri_m = (0.5 * (pb - pa).cross(pc - pa).length() * weight / 3.0).clamp(1e-4, 0.25);
            for v in [a, b, c] { masses[v as usize] += tri_m; }
            for (u, v, w) in [(a, b, c), (b, c, a), (c, a, b)] { edge_wings.entry(if u < v { (u, v) } else { (v, u) }).or_default().push(w); }
        }
        let pleat_set: HashSet<(u32, u32)> = spec.pleat_edges.iter().filter_map(|&[u, v]| {
            let (pu, pv) = (*weld.vertex_to_particle.get(u as usize)?, *weld.vertex_to_particle.get(v as usize)?);
            (pu != pv).then_some(if pu < pv { (pu, pv) } else { (pv, pu) })
        }).collect();
        let (mut stretch_edges, mut rest_edge_lengths, mut bend_pairs) = (Vec::with_capacity(edge_wings.len()), Vec::with_capacity(edge_wings.len()), Vec::new());
        for ((u, v), wings) in edge_wings {
            stretch_edges.push([u, v]);
            rest_edge_lengths.push((weld.particle_positions[v as usize] - weld.particle_positions[u as usize]).length().max(1e-5));
            if wings.len() >= 2 && wings[0] != wings[1] {
                let (w0, w1) = (wings[0], wings[1]);
                let (rest_angle, _, _) = dihedral_angle(weld.particle_positions[u as usize], weld.particle_positions[v as usize], weld.particle_positions[w0 as usize], weld.particle_positions[w1 as usize]);
                let rest_distance = (weld.particle_positions[w1 as usize] - weld.particle_positions[w0 as usize]).length().max(1e-5);
                bend_pairs.push(TinyNedoBendPair { edge_a: u, edge_b: v, wing_a: w0, wing_b: w1, rest_angle, rest_distance, is_pleat: pleat_set.contains(&(u, v)) });
            }
        }
        let mut pin_mask = vec![false; pcount];
        for &v in &spec.pins { if let Some(&pid) = weld.vertex_to_particle.get(v as usize) { pin_mask[pid as usize] = true; } }
        let pins = pin_mask.iter().enumerate().filter_map(|(i, &p)| p.then_some(i as u32)).collect();
        let rest_positions = weld.particle_positions.clone();
        Self {
            mesh_name: spec.mesh_name.clone(), fabric: spec.fabric, clearance_m: spec.clearance_m.max(1e-4),
            iterations: spec.iterations.clamp(2, 64), weld, positions: rest_positions.clone(), rest_positions,
            velocities: vec![Vec3::ZERO; pcount], pin_mask, pins, masses, stretch_edges, rest_edge_lengths, bend_pairs,
        }
    }
    pub fn step(&mut self, dt: f32, gravity: [f32; 3], wind: [f32; 3], colliders: &[BodyCollider]) -> NedoStepMetrics {
        let pcount = self.positions.len();
        if pcount == 0 || dt <= 1e-6 { return self.measure_metrics(colliders); }
        let [weight, bend_p, stretch_p, damping] = self.fabric.params();
        let (g, w_vec, aero) = (Vec3::from_array(gravity), Vec3::from_array(wind), (1.15 - 0.55 * weight).clamp(0.25, 1.2));
        let mut ext_force = vec![Vec3::ZERO; pcount];
        for &[a, b, c] in &self.weld.particle_triangles {
            let (ia, ib, ic) = (a as usize, b as usize, c as usize);
            let n = (self.positions[ib] - self.positions[ia]).cross(self.positions[ic] - self.positions[ia]);
            let twice_area = n.length();
            if twice_area <= 1e-7 { continue; }
            let n_hat = n / twice_area;
            let rel = w_vec - (self.velocities[ia] + self.velocities[ib] + self.velocities[ic]) / 3.0;
            let f = (0.5 * twice_area) * aero * (0.45 * rel.dot(n_hat) * n_hat + 0.25 * rel) / 3.0;
            for idx in [ia, ib, ic] { ext_force[idx] += f; }
        }
        let inv_dt2 = 1.0 / (dt * dt);
        let x_tilde: Vec<Vec3> = (0..pcount).map(|i| if self.pin_mask[i] { self.rest_positions[i] } else {
            let accel = g * (0.65 + 0.55 * weight) + ext_force[i] / self.masses[i];
            self.positions[i] + self.velocities[i] * dt + accel * (dt * dt)
        }).collect();
        let (k_stretch, k_bend, k_wing) = (140.0 + 380.0 * stretch_p, 0.35 + 6.5 * bend_p, 18.0 + 95.0 * bend_p);
        let (mut x_cur, mut x_prev) = (x_tilde.clone(), x_tilde.clone());
        let (mut collided, mut grad, mut h_diag) = (vec![false; pcount], vec![Vec3::ZERO; pcount], vec![0.0f32; pcount]);
        // WHY(invariant): Interleaved projection keeps free particles outside `BodyCollider` while pinned and face contacts remain measurable.
        for iter in 0..self.iterations {
            for i in 0..pcount { let mw = self.masses[i] * inv_dt2; grad[i] = (x_cur[i] - x_tilde[i]) * mw; h_diag[i] = mw.max(1e-4); }
            for (ei, &[a, b]) in self.stretch_edges.iter().enumerate() {
                let (ia, ib) = (a as usize, b as usize);
                let delta = x_cur[ib] - x_cur[ia];
                let dist = delta.length();
                if dist > 1e-7 { let f = (delta / dist) * (k_stretch * (dist - self.rest_edge_lengths[ei])); grad[ia] -= f; grad[ib] += f; }
                h_diag[ia] += k_stretch; h_diag[ib] += k_stretch;
            }
            for bp in &self.bend_pairs {
                let (e0, e1, w0, w1) = (bp.edge_a as usize, bp.edge_b as usize, bp.wing_a as usize, bp.wing_b as usize);
                let mult = if bp.is_pleat { 2.5 } else { 1.0 };
                let (theta, n1, n2) = dihedral_angle(x_cur[e0], x_cur[e1], x_cur[w0], x_cur[w1]);
                let (kb, kw, d_theta) = (k_bend * mult, k_wing * mult, (theta - bp.rest_angle).clamp(-1.5, 1.5));
                let (g_w0, g_w1) = (-n1 * (kb * d_theta), -n2 * (kb * d_theta));
                let g_e = -0.5 * (g_w0 + g_w1);
                grad[w0] += g_w0; grad[w1] += g_w1; grad[e0] += g_e; grad[e1] += g_e;
                let wd = x_cur[w1] - x_cur[w0];
                let wlen = wd.length();
                if wlen > 1e-7 { let wf = (wd / wlen) * (kw * (wlen - bp.rest_distance)); grad[w0] -= wf; grad[w1] += wf; }
                h_diag[w0] += kb + kw; h_diag[w1] += kb + kw; h_diag[e0] += kb; h_diag[e1] += kb;
            }
            let beta = if iter >= 2 { 0.30 } else { 0.0 };
            for i in 0..pcount {
                if self.pin_mask[i] { x_prev[i] = self.rest_positions[i]; x_cur[i] = self.rest_positions[i]; continue; }
                let mom = if collided[i] { Vec3::ZERO } else { (x_cur[i] - x_prev[i]) * beta };
                let next_p = x_cur[i] - (grad[i] / h_diag[i]) * 0.65 + mom;
                x_prev[i] = x_cur[i];
                x_cur[i] = if next_p.is_finite() { next_p } else { x_prev[i] };
                collided[i] = project_all_colliders(&mut x_cur[i], self.clearance_m, colliders);
            }
        }
        for _ in 0..2 {
            for sample in self.face_samples() {
                let p = centroid(&x_cur, sample);
                let mut q = p;
                if !project_all_colliders(&mut q, self.clearance_m, colliders) { continue; }
                let free = sample.iter().filter(|&&i| !self.pin_mask[i as usize]).count();
                let shift = (q - p).clamp_length_max(self.clearance_m) * (sample.len() as f32 / free.max(1) as f32);
                for &i in sample { if !self.pin_mask[i as usize] { x_cur[i as usize] += shift; } }
            }
        }
        let damp = (1.0 - damping).clamp(0.65, 0.99);
        for i in 0..pcount {
            if self.pin_mask[i] { self.velocities[i] = Vec3::ZERO; self.positions[i] = self.rest_positions[i]; } else {
                project_all_colliders(&mut x_cur[i], self.clearance_m, colliders);
                let vel = ((x_cur[i] - self.positions[i]) / dt) * damp;
                self.velocities[i] = if vel.is_finite() { vel.clamp_length_max(15.0) } else { Vec3::ZERO };
                self.positions[i] = x_cur[i];
            }
        }
        self.measure_metrics(colliders)
    }
    pub fn settle_drape(&mut self, steps: u32, dt: f32, gravity: [f32; 3], wind: [f32; 3], colliders: &[BodyCollider]) -> NedoStepMetrics {
        if steps == 0 { return self.measure_metrics(colliders); }
        let mut metrics = self.step(dt, gravity, wind, colliders);
        for _ in 1..steps {
            let m = self.step(dt, gravity, wind, colliders);
            metrics.max_penetration_m = metrics.max_penetration_m.max(m.max_penetration_m);
            metrics.max_penetrating_vertices = metrics.max_penetrating_vertices.max(m.penetrating_vertices);
            metrics.penetrating_vertices = metrics.max_penetrating_vertices;
            metrics.all_finite &= m.all_finite;
            metrics.max_velocity = metrics.max_velocity.max(m.max_velocity);
            metrics.mean_stretch_error = m.mean_stretch_error;
        }
        metrics
    }
    fn face_samples(&self) -> impl Iterator<Item = &[u32]> {
        self.stretch_edges.iter().map(|e| &e[..]).chain(self.weld.particle_triangles.iter().map(|t| &t[..]))
    }
    pub fn check_layer_clearance(&self, other: &Self, minimum_m: f32) -> bool {
        if !(minimum_m.is_finite() && minimum_m >= 0.) || self.positions.iter().chain(&other.positions).any(|v| !v.is_finite()) { return false; }
        self.layer_faces().all(|a| other.layer_faces().all(|b| {
            let separated = |axis: Vec3| {
                let Some(n) = axis.try_normalize() else { return false; };
                let span = |t: [Vec3; 3]| Vec3::from(t.map(|v| v.dot(n)));
                let (x, y) = (span(a), span(b));
                (x.min_element() - y.max_element()).max(y.min_element() - x.max_element()) >= minimum_m
            };
            let normal = |[p,q,r]: [Vec3; 3]| (q-p).cross(r-p);
            Vec3::AXES.into_iter().any(separated) || separated(normal(a)) || separated(normal(b)) || (0..3).any(|i| (0..3).any(|j| {
                let (u,v,d) = (a[(i+1)%3]-a[i], b[(j+1)%3]-b[j], a[i]-b[j]);
                [d, u.cross(v), u.cross(d).cross(u), v.cross(d).cross(v)].into_iter().any(separated)
            }))
        }))
    }
    fn layer_faces(&self) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        self.weld.particle_triangles.iter().map(|t| t.map(|i| self.positions[i as usize]))
            .chain(self.positions.iter().map(|&p| [p; 3]))
    }
    pub fn scatter_to_mesh(&self) -> Vec<[f32; 3]> {
        self.weld.vertex_to_particle.iter().map(|&pid| self.positions[pid as usize].to_array()).collect()
    }
    pub fn measure_metrics(&self, colliders: &[BodyCollider]) -> NedoStepMetrics {
        let mut max_pen = 0.0f32;
        let max_vel = self.velocities.iter().map(|v| v.length()).fold(0., f32::max);
        let all_finite = self.positions.iter().chain(&self.velocities).all(|p| p.is_finite());
        let samples = self.face_samples().map(|s| centroid(&self.positions, s));
        let vertices = self.weld.vertex_to_particle.iter().map(|&pid| self.positions[pid as usize]);
        let pen_verts = vertices.chain(samples).filter(|&p| {
            let depth = colliders.iter().map(|c| -c.signed_distance_and_normal(p).0).fold(0.0f32, f32::max);
            max_pen = max_pen.max(depth);
            depth > 1e-5
        }).count();
        let mean_stretch_error = if self.stretch_edges.is_empty() { 0.0 } else {
            self.stretch_edges.iter().enumerate().map(|(i, &[a, b])| ((self.positions[b as usize] - self.positions[a as usize]).length() - self.rest_edge_lengths[i]).abs()).sum::<f32>() / self.stretch_edges.len() as f32
        };
        NedoStepMetrics { max_penetration_m: max_pen, penetrating_vertices: pen_verts, max_penetrating_vertices: pen_verts, mean_stretch_error, max_velocity: max_vel, all_finite }
    }
    pub fn to_webgpu_payload(&self, colliders: &[BodyCollider]) -> TinyNedoWebGpuPayload {
        TinyNedoWebGpuPayload {
            version: "1.0.0".into(), mesh_name: self.mesh_name.clone(), particle_count: self.positions.len() as u32,
            vertex_to_particle: self.weld.vertex_to_particle.clone(), particles: self.positions.iter().map(|p| p.to_array()).collect(),
            welded_seams: self.weld.welded_seams.clone(), stretch_edges: self.stretch_edges.clone(), rest_edge_lengths: self.rest_edge_lengths.clone(),
            bend_pairs: self.bend_pairs.clone(), pins: self.pins.clone(), fabric_params: self.fabric.params(),
            clearance_m: self.clearance_m, iterations: self.iterations, colliders: colliders.iter().map(BodyCollider::to_tiny_nedo).collect(),
        }
    }
}
#[derive(Debug, Clone)]
pub struct SpringJointState { pub spec: SpringJointSpec, pub head_pos: Vec3, pub rest_dir: Vec3, pub bone_length: f32, pub current_tail: Vec3, pub prev_tail: Vec3 }
#[derive(Debug, Clone)]
pub struct SpringChainState { pub name: String, pub kind: SpringChainKind, pub wind_scale: f32, pub joints: Vec<SpringJointState> }
#[derive(Debug, Clone)]
pub struct JiggleZoneState { pub spec: JiggleZoneSpec, pub rest_pos: Vec3, pub offset: Vec3, pub velocity: Vec3 }
pub struct SpringBoneSolver { pub chains: Vec<SpringChainState>, pub jiggle_zones: Vec<JiggleZoneState> }
impl SpringBoneSolver {
    pub fn new(chains: &[SpringBoneChain], initial_positions: &HashMap<String, [f32; 3]>, jiggle_zones: &[JiggleZoneSpec]) -> Self {
        let chain_states = chains.iter().map(|chain| {
            let mut joints = Vec::with_capacity(chain.joints.len());
            let mut cursor = Vec3::new(0.0, 1.5, -0.08);
            for (idx, j) in chain.joints.iter().enumerate() {
                let head = initial_positions.get(&j.bone_name).map(|p| Vec3::from_array(*p)).unwrap_or(cursor);
                let next_head = chain.joints.get(idx + 1).and_then(|nj| initial_positions.get(&nj.bone_name)).map(|p| Vec3::from_array(*p)).unwrap_or(head + Vec3::new(0.0, -0.12, 0.0));
                let delta = next_head - head;
                let (bone_length, rest_dir) = (delta.length().max(0.04), if delta.length() > 1e-5 { delta.normalize() } else { Vec3::NEG_Y });
                let tail = head + rest_dir * bone_length;
                cursor = tail;
                joints.push(SpringJointState { spec: j.clone(), head_pos: head, rest_dir, bone_length, current_tail: tail, prev_tail: tail });
            }
            SpringChainState { name: chain.name.clone(), kind: chain.kind, wind_scale: chain.wind_scale, joints }
        }).collect();
        let jiggle_states = jiggle_zones.iter().map(|z| JiggleZoneState {
            spec: z.clone(), rest_pos: initial_positions.get(&z.bone_name).map(|p| Vec3::from_array(*p)).unwrap_or(Vec3::new(0.0, 1.25, 0.09)),
            offset: Vec3::ZERO, velocity: Vec3::ZERO,
        }).collect();
        Self { chains: chain_states, jiggle_zones: jiggle_states }
    }
    pub fn step(&mut self, dt: f32, wind: [f32; 3], colliders: &[BodyCollider]) {
        if dt <= 1e-6 { return; }
        let wind_v = Vec3::from_array(wind);
        for chain in &mut self.chains {
            let mut parent_tail: Option<Vec3> = None;
            for j in &mut chain.joints {
                if let Some(pt) = parent_tail { j.head_pos = pt; }
                let inertia = (j.current_tail - j.prev_tail) * (1.0 - j.spec.drag.clamp(0.0, 0.98));
                let g_dir = Vec3::from_array(j.spec.gravity_dir).normalize_or_zero();
                let force = j.rest_dir * j.spec.stiffness.max(0.0) + g_dir * j.spec.gravity_power + wind_v * chain.wind_scale;
                let mut next = j.current_tail + inertia + force * dt;
                let radius = j.spec.hit_radius.max(1e-4);
                for _ in 0..4 {
                    next = j.head_pos + (next - j.head_pos).normalize_or(j.rest_dir) * j.bone_length;
                    if !project_all_colliders(&mut next, radius, colliders) { break; }
                }
                let dir = (next - j.head_pos).normalize_or(j.rest_dir);
                let (u, v) = dir.any_orthonormal_pair();
                'angles: for ring in 0..=32 {
                    let (sin, cos) = (ring as f32 * std::f32::consts::PI / 32.).sin_cos();
                    for sector in 0..if ring == 0 { 1 } else { 32 } {
                        let (s, c) = (sector as f32 * std::f32::consts::TAU / 32.).sin_cos();
                        let p = j.head_pos + (dir * cos + (u * c + v * s) * sin) * j.bone_length;
                        if clear(p, radius, colliders) { next = p; break 'angles; }
                    }
                }
                j.prev_tail = j.current_tail;
                j.current_tail = if next.is_finite() { next } else { j.prev_tail };
                parent_tail = Some(j.current_tail);
            }
        }
        for z in &mut self.jiggle_zones {
            let (k, c) = (z.spec.stiffness.max(0.1) * 40.0, z.spec.damping.clamp(0.05, 1.0) * 12.0);
            let accel = -k * z.offset - c * z.velocity + Vec3::new(0.0, -9.81 * z.spec.gravity_scale * 0.02, 0.0) + wind_v * 0.15;
            z.velocity += accel * dt;
            z.offset += z.velocity * dt;
            let (limit, len) = (z.spec.squash_limit.max(1e-4), z.offset.length());
            if len > limit {
                let n = z.offset / len;
                z.offset = n * limit;
                let outward = z.velocity.dot(n);
                if outward > 0.0 { z.velocity -= n * outward; }
            }
        }
    }
    pub fn joint_tail_positions(&self) -> HashMap<String, [f32; 3]> {
        let mut out = HashMap::new();
        for c in &self.chains { for j in &c.joints { out.insert(j.spec.bone_name.clone(), j.current_tail.to_array()); } }
        for z in &self.jiggle_zones { out.insert(z.spec.bone_name.clone(), (z.rest_pos + z.offset).to_array()); }
        out
    }
}
