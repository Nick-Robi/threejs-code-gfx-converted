use std::collections::{BTreeMap, HashMap, HashSet};
use glam::Vec3;
use t2a_types::{ColliderShapeKind, JiggleZoneSpec, NedoClothSpec, NedoConnectivity, NedoFabricPreset, SpringBoneChain,
    SpringChainKind, SpringJointSpec, TinyNedoBendPair, TinyNedoCollider, TinyNedoWebGpuPayload};
#[derive(Debug, Clone, PartialEq)] pub struct BodyCollider { pub name: String, pub shape: ColliderShapeKind, pub point_a: Vec3, pub point_b: Vec3, pub radius: f32 }
impl BodyCollider {
    pub fn sphere(name: impl Into<String>, center: [f32; 3], radius: f32) -> Self {
        Self { shape: ColliderShapeKind::Sphere, ..Self::capsule(name,center,center,radius) }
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
        let (sdf, n) = self.signed_distance_and_normal(p); if sdf < clearance { (p + n * (clearance - sdf), true) } else { (p, false) }
    }
    pub fn to_tiny_nedo(&self) -> TinyNedoCollider {
        TinyNedoCollider { name: self.name.clone(), shape: self.shape, point_a: self.point_a.to_array(), point_b: self.point_b.to_array(), radius: self.radius }
    }
}
fn clear(p: Vec3, radius: f32, colliders: &[BodyCollider]) -> bool { colliders.iter().all(|c| c.signed_distance_and_normal(p).0 >= radius) }
fn project_all_colliders(p: &mut Vec3, radius: f32, colliders: &[BodyCollider]) -> bool {
    let start = *p;
    for c in colliders.iter().chain(colliders.iter().rev()) { *p = c.project_out(*p, radius + 1e-6).0; }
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
#[derive(Debug, Clone)] pub struct SeamWeldMap { pub particle_positions: Vec<Vec3>, pub vertex_to_particle: Vec<u32>, pub particle_to_vertices: Vec<Vec<u32>>, pub welded_seams: Vec<[u32; 2]>, pub particle_triangles: Vec<[u32; 3]> }
pub fn weld_seams(positions: &[[f32; 3]], indices: &[u32], explicit_seams: &[[u32; 2]], weld_epsilon: f32) -> SeamWeldMap {
    let (n, mut groups) = (positions.len(), NedoConnectivity::new(positions.len()));
    for &pair in explicit_seams { groups.connect(pair); }
    if weld_epsilon > 0.0 && n > 1 {
        let (eps_sq, inv_cell) = (weld_epsilon * weld_epsilon, 1.0 / (weld_epsilon * 4.0).max(1e-6));
        let mut buckets: HashMap<(i64, i64, i64), Vec<u32>> = HashMap::with_capacity(n);
        for (i, pos) in positions.iter().enumerate() {
            let p = Vec3::from_array(*pos);
            let (cx, cy, cz) = ((p.x * inv_cell).floor() as i64, (p.y * inv_cell).floor() as i64, (p.z * inv_cell).floor() as i64);
            for dx in -1..=1 { for dy in -1..=1 { for dz in -1..=1 {
                if let Some(list) = buckets.get(&(cx + dx, cy + dy, cz + dz)) {
                    for &o in list { if p.distance_squared(positions[o as usize].into()) <= eps_sq { groups.connect([o,i as u32]); } }
                }
            }}}
            buckets.entry((cx, cy, cz)).or_default().push(i as u32);
        }
    }
    let (vertex_to_particle,particle_to_vertices) = groups.groups();
    let particle_positions = particle_to_vertices.iter().map(|vs| vs.iter().map(|&v| Vec3::from(positions[v as usize])).sum::<Vec3>() / vs.len() as f32).collect();
    let welded_seams = particle_to_vertices.iter().flat_map(|vs| vs.iter().skip(1).map(|&v| [vs[0], v])).collect();
    let particle_triangles = indices.as_chunks::<3>().0.iter().filter_map(|t| {
        let (pa, pb, pc) = (*vertex_to_particle.get(t[0] as usize)?, *vertex_to_particle.get(t[1] as usize)?, *vertex_to_particle.get(t[2] as usize)?);
        (pa != pb && pb != pc && pc != pa).then_some([pa, pb, pc])
    }).collect();
    SeamWeldMap { particle_positions, vertex_to_particle, particle_to_vertices, welded_seams, particle_triangles }
}
#[derive(Debug, Clone, Copy, PartialEq)] pub struct NedoStepMetrics { pub max_penetration_m: f32, pub penetrating_vertices: usize, pub max_penetrating_vertices: usize, pub mean_stretch_error: f32, pub max_velocity: f32, pub all_finite: bool }
fn dihedral_angle([a,b,c,d]: [Vec3;4]) -> f32 {
    let (n,m) = (normal([a,b,c]).normalize_or_zero(), normal([b,a,d]).normalize_or_zero());
    n.cross(m).dot((b-a).normalize_or_zero()).atan2(n.dot(m))
}
fn centroid(x: &[Vec3], sample: &[u32]) -> Vec3 { sample.iter().map(|&i| x[i as usize]).sum::<Vec3>() / sample.len() as f32 }
fn distance(x: &mut [Vec3], inv: &[f32], [i,j]: [u32; 2], rest: f32, alpha: f32, lambda: &mut f32, limit: f32) {
    let (i,j) = (i as usize, j as usize);
    let (d, w) = (x[j] - x[i], inv[i] + inv[j]); let length = d.length();
    if w == 0. || length < 1e-8 { return; }
    let c = length - rest - (length-rest).clamp(-limit * rest,limit * rest);
    let dl = -(c + alpha * *lambda) / (w + alpha); *lambda += dl;
    let correction = d * (dl / length);
    x[i] -= inv[i] * correction; x[j] += inv[j] * correction;
}
type Face = [Vec3; 3];
fn edges([a,b,c]: Face) -> [Vec3; 3] { [b-a,c-b,a-c] }
fn normal([a,b,c]: Face) -> Vec3 { (b-a).cross(c-a) }
fn interior_contact(x: &[Vec3], ids: &[u32], body: &BodyCollider) -> Option<(f32, Vec3)> {
    let (a, b) = (x[ids[0] as usize], x[ids[1] as usize]);
    let axis = if body.shape == ColliderShapeKind::Capsule { body.point_b - body.point_a } else { Vec3::ZERO };
    let (e, rel) = ((b - a).try_normalize()?, body.point_a - a);
    let face = ids.get(2).map(|&i| x[i as usize]);
    let n = match face { Some(c) => e.cross(c - a).try_normalize()?, None => e.cross(axis).normalize_or(e.any_orthonormal_vector()) };
    let offset = |v: Vec3| if face.is_some() { n * v.dot(n) } else { v - e * v.dot(e) };
    let d = offset(axis);
    let t = (-offset(rel).dot(d) / d.length_squared().max(1e-20)).clamp(0., 1.);
    let delta = -offset(rel + axis * t);
    let p = body.point_a + axis * t + delta;
    if let Some(c) = face {
        if (b-a).cross(p-a).dot(n) <= 0. || (c-b).cross(p-b).dot(n) <= 0. || (a-c).cross(p-c).dot(n) <= 0. { return None; }
    } else if e.dot(p-a) <= 0. || e.dot(p-b) >= 0. { return None; }
    let dir = if delta.length_squared() > 1e-14 { delta.normalize() } else { n };
    Some((delta.length() - body.radius, dir))
}
fn ray_hit(o: Vec3, d: Vec3, [a,b,c]: Face) -> bool {
    let (e, f, t) = (b-a, c-a, o-a);
    let (p,q) = (d.cross(f), t.cross(e)); let det = e.dot(p);
    if det.abs() < 1e-15 { return false; }
    let (u,v,s) = (t.dot(p)/det, d.dot(q)/det, f.dot(q)/det);
    u >= 0. && v >= 0. && u+v <= 1. && (0.0..=1.).contains(&s)
}
fn separation(a: Face, b: Face, bias: Vec3, margin: f32) -> Option<Vec3> {
    let mut best = (f32::NEG_INFINITY, Vec3::ZERO);
    let mut test = |axis: Vec3| {
        let Some(n) = axis.try_normalize() else { return false; };
        let (x,y) = (Vec3::from(a.map(|p| p.dot(n))), Vec3::from(b.map(|p| p.dot(n))));
        for (gap, n) in [(x.min_element()-y.max_element(), n), (y.min_element()-x.max_element(), -n)] {
            if gap > margin { return true; }
            if gap + bias.dot(n) > best.0 { best = (gap + bias.dot(n),n); }
        }
        false
    };
    if test(normal(b)) || test(normal(a)) { return None; }
    for (i,u) in edges(a).into_iter().enumerate() { for (j,v) in edges(b).into_iter().enumerate() {
        let d = a[i]-b[j];
        if test(u.cross(v)) || test(d) || test(u.cross(d).cross(u)) || test(v.cross(d).cross(v)) { return None; }
    }}
    Some(best.1)
}
#[derive(Clone, Debug, Default)] pub struct ObstacleSurface { pub capsules: Vec<BodyCollider>, faces: Vec<(Face,Vec3,Vec3,Option<usize>)>, cells: HashMap<glam::IVec3,Vec<usize>> }
fn cells(lo: Vec3, hi: Vec3, mut visit: impl FnMut(glam::IVec3)) {
    let (l,h) = ((lo*25.).floor().as_ivec3(), (hi*25.).floor().as_ivec3());
    for x in l.x..=h.x { for y in l.y..=h.y { for z in l.z..=h.z { visit(glam::IVec3::new(x,y,z)); }}}
}
impl ObstacleSurface {
    pub fn push(&mut self, tri: [[f32; 3]; 3]) {
        let [a,b,c] = tri.map(Vec3::from); let (lo,hi) = (a.min(b).min(c), a.max(b).max(c));
        cells(lo,hi,|k| self.cells.entry(k).or_default().push(self.faces.len()));
        let cap = self.capsules.iter().position(|s| [a,b,c].iter().all(|&p| s.signed_distance_and_normal(p).0<=0.));
        self.faces.push(([a,b,c],lo,hi,cap));
    }
    fn contacts(&self, solver: &NedoClothSolver, gap: f32, outer: bool) -> Vec<([u32;3], Vec3, f32)> {
        let (mut out, mut seen) = (Vec::new(), vec![usize::MAX; self.faces.len()]);
        for (idx, &ids) in solver.weld.particle_triangles.iter().enumerate() {
            let [a,b,c] = ids.map(|i| solver.positions[i as usize]); let (lo,hi) = (a.min(b).min(c)-gap, a.max(b).max(c)+gap);
            cells(lo,hi,|k| for &j in self.cells.get(&k).into_iter().flatten() {
                if std::mem::replace(&mut seen[j],idx) == idx { continue; }
                let (tri,l,h,cap) = self.faces[j];
                if l.cmpgt(hi).any() || lo.cmpgt(h).any() { continue; }
                if cap.is_some_and(|k| self.capsules[k].signed_distance_and_normal(a).0 > gap + a.distance(b).max(a.distance(c))) {continue;}
                let bias = if outer { (solver.center - (a+b+c)/3.).with_y(0.) } else { normal(tri) }.normalize_or_zero() * 0.0002;
                let hit = |s: Face,t| s.into_iter().zip(edges(s)).any(|(p,d)| ray_hit(p,d,t));
                let crossed = hit([a,b,c],tri) || hit(tri,[a,b,c]);
                if let Some(axis) = separation([a,b,c],tri,bias,gap).or_else(|| crossed.then(|| normal(tri).normalize_or_zero())) {
                    out.push((ids,axis,Vec3::from(tri.map(|p| axis.dot(p))).max_element()+gap));
                }
            });
        }
        out
    }
}
pub struct NedoClothSolver {
    pub garment_meshes: Vec<String>, center: Vec3, anchors: Vec<Vec3>, planes: Vec<([u32;3],Vec3,f32)>,
    pub mesh_name: String, pub fabric: NedoFabricPreset, pub clearance_m: f32, pub iterations: u32,
    pub weld: SeamWeldMap, pub rest_positions: Vec<Vec3>, pub positions: Vec<Vec3>, pub velocities: Vec<Vec3>,
    pub pin_mask: Vec<bool>, pub pins: Vec<u32>, masses: Vec<f32>,
    stretch_edges: Vec<[u32; 2]>, rest_edge_lengths: Vec<f32>, bend_pairs: Vec<TinyNedoBendPair>,
}
impl NedoClothSolver {
    pub fn new(positions: &[[f32; 3]], indices: &[u32], spec: &NedoClothSpec, weld_epsilon: f32) -> Self {
        let weld = weld_seams(positions, indices, &spec.seams, weld_epsilon);
        let (pcount,weight) = (weld.particle_positions.len(), spec.fabric.params()[0]);
        let (mut masses,mut edge_wings) = (vec![1e-3f32; pcount], BTreeMap::<_,Vec<u32>>::new());
        for &[a, b, c] in &weld.particle_triangles {
            let tri_m = (normal([a,b,c].map(|i|weld.particle_positions[i as usize])).length() * weight / 6.).clamp(1e-4, 0.25);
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
                let rest_angle = dihedral_angle([u,v,w0,w1].map(|i| weld.particle_positions[i as usize]));
                let rest_distance = (weld.particle_positions[w1 as usize] - weld.particle_positions[w0 as usize]).length().max(1e-5);
                bend_pairs.push(TinyNedoBendPair { edge_a: u, edge_b: v, wing_a: w0, wing_b: w1, rest_angle, rest_distance, is_pleat: pleat_set.contains(&(u, v)) });
            }
        }
        let mut pin_mask = vec![false; pcount];
        for &v in &spec.pins { if let Some(&pid) = weld.vertex_to_particle.get(v as usize) { pin_mask[pid as usize] = true; } }
        let pins = pin_mask.iter().enumerate().filter_map(|(i, &p)| p.then_some(i as u32)).collect();
        let rest_positions = weld.particle_positions.clone();
        Self {
            anchors: Vec::new(), planes: vec![], garment_meshes: vec![spec.mesh_name.clone()], center: rest_positions.iter().sum::<Vec3>() / pcount.max(1) as f32,
            mesh_name: spec.mesh_name.clone(), fabric: spec.fabric, clearance_m: spec.clearance_m.max(1e-4),
            iterations: spec.iterations.clamp(2, 64), weld, positions: rest_positions.clone(), rest_positions,
            velocities: vec![Vec3::ZERO; pcount], pin_mask, pins, masses, stretch_edges, rest_edge_lengths, bend_pairs,
        }
    }
    pub fn step(&mut self, dt: f32, gravity: [f32; 3], wind: [f32; 3], colliders: &[BodyCollider]) -> NedoStepMetrics {
        if dt <= 1e-6 { return self.measure_metrics(colliders); }
        let [weight, bend, stretch, damping] = self.fabric.params();
        let inv: Vec<_> = self.masses.iter().zip(&self.pin_mask).map(|(m,p)| if *p {0.} else {1./m}).collect();
        let substeps = if self.anchors.is_empty() { 1 } else { 2 }; let h = dt / substeps as f32;
        let (mut lambda, mut wing) = (vec![0.; self.stretch_edges.len()], vec![0.; self.bend_pairs.len()]);
        let mut force = vec![Vec3::ZERO; inv.len()];
        for _ in 0..substeps {
            lambda.fill(0.); wing.fill(0.); force.fill(Vec3::ZERO);
            for &ids in &self.weld.particle_triangles {
                let n = normal(ids.map(|i| self.positions[i as usize]));
                let rel = Vec3::from(wind) - centroid(&self.velocities,&ids);
                let f = (0.45 * rel.dot(n) * n.normalize_or_zero() + 0.25 * rel * n.length()) * ((1.15 - 0.55*weight)/6.);
                for i in ids { force[i as usize] += f; }
            }
            let mut x = self.positions.clone();
            for (i,p) in x.iter_mut().enumerate() { if inv[i] > 0. { *p += self.velocities[i]*h + (Vec3::from(gravity) + force[i]*inv[i])*(h*h); } }
            let alpha = (1.-stretch)*0.0001/(h*h);
            // WHY(invariant): Interleaved projection keeps free particles outside `BodyCollider` while pinned and face contacts remain measurable.
            for _ in 0..self.iterations {
                for (b,lam) in self.bend_pairs.iter().zip(&mut wing) {
                    let flex = (1.-bend)*0.06 / (h*h*if b.is_pleat { 2.5 } else { 1. });
                    distance(&mut x, &inv, [b.wing_a,b.wing_b], b.rest_distance, flex, lam, 0.);
                }
                for (k,&ij) in self.stretch_edges.iter().enumerate() { distance(&mut x,&inv,ij,self.rest_edge_lengths[k],alpha,&mut lambda[k],0.); }
                self.project_planes(&mut x,&inv);
                for (p,&w) in x.iter_mut().zip(&inv) { if w > 0. { project_all_colliders(p,self.clearance_m,colliders); } }
            }
            for (&ij,&rest) in self.stretch_edges.iter().zip(&self.rest_edge_lengths) { distance(&mut x,&inv,ij,rest,0.,&mut 0.,0.025); }
            self.project_planes(&mut x,&inv);
            for body in colliders { for ids in self.contact_features() {
                let Some((sdf, n)) = interior_contact(&x, ids, body) else { continue; };
                if sdf >= self.clearance_m { continue; }
                let delta = n * (self.clearance_m + 1e-6 - sdf).min(self.clearance_m);
                for &i in ids { if inv[i as usize] > 0. { x[i as usize] += delta; } }
            }}
            for (i,p) in x.iter_mut().enumerate() {
                if inv[i] > 0. { project_all_colliders(p,self.clearance_m,colliders); }
                self.velocities[i] = ((*p-self.positions[i])*((1.-damping).powf(1./substeps as f32)/h)).clamp_length_max(15.);
            }
            self.positions = x;
        }
        self.measure_metrics(colliders)
    }
    fn project_planes(&self,x: &mut [Vec3],inv: &[f32]) {
        for (p,&a) in x.iter_mut().zip(&self.anchors) { *p = a + (*p-a).clamp_length_max(0.005); }
        for &(ids,n,min) in &self.planes { for i in ids.map(|i| i as usize) { if inv[i] > 0. { x[i] += n*(min-n.dot(x[i])).max(0.); } }}
    }
    pub fn fit_surfaces(&mut self, body: &ObstacleSurface, layers: &ObstacleSurface, passes: usize, fit_pins: bool) {
        let inv: Vec<_> = self.pin_mask.iter().map(|&p| if p && !fit_pins {0.} else {1.}).collect();
        self.planes.clear(); self.anchors.clone_from(&self.positions);
        for pass in 0..passes {
            let gap = if pass == 0 {0.008} else {0.0027};
            let mut constraints = body.contacts(self,gap,false); constraints.extend(layers.contacts(self,gap,true));
            if constraints.is_empty() && self.relative_stretch().1 < 0.04 {break;}
            self.planes.extend(constraints.into_iter().map(|(ids,n,p)|(ids,n,p-gap+0.00275)));
            let mut x = self.positions.clone();
            for _ in 0..20 {
                for (&ij,&rest) in self.stretch_edges.iter().zip(&self.rest_edge_lengths) { distance(&mut x,&inv,ij,rest,0.,&mut 0.,0.014); }
                self.project_planes(&mut x,&inv);
            }
            self.positions = x;
        }
    }
    pub fn check_inter_layer_clearance(&self, surface: &ObstacleSurface, gap: f32) -> usize {
        if !gap.is_finite() || gap < 0. || self.positions.iter().any(|p| !p.is_finite()) {return usize::MAX;}
        let mut components = NedoConnectivity::new(self.positions.len());
        for &pair in &self.stretch_edges {components.connect(pair);}
        let enclosed = components.groups().1.iter().filter(|group| {
            let (p,d) = (self.positions[group[0] as usize], Vec3::new(100.,31.73,19.57));
            [d,-d].iter().all(|&dir| surface.faces.iter().filter(|(t,..)| ray_hit(p,dir,*t)).map(|(t,..)| normal(*t).dot(dir).signum()).sum::<f32>() != 0.)
        }).count();
        surface.contacts(self,gap,false).len() + enclosed
    }
    pub fn relative_stretch(&self) -> (f32,f32) {
        let (mut total,mut peak) = (0.,0.0_f32);
        for (&[i,j],&rest) in self.stretch_edges.iter().zip(&self.rest_edge_lengths) {
            let strain = (self.positions[i as usize].distance(self.positions[j as usize])/rest-1.).abs();
            total += strain; peak = peak.max(strain);
        }
        (total / self.stretch_edges.len().max(1) as f32,peak)
    }
    pub fn settle_drape(&mut self, steps: u32, dt: f32, gravity: [f32; 3], wind: [f32; 3], colliders: &[BodyCollider]) -> NedoStepMetrics {
        if steps == 0 { return self.measure_metrics(colliders); }
        let mut metrics = self.step(dt, gravity, wind, colliders);
        for _ in 1..steps {
            let m = self.step(dt, gravity, wind, colliders);
            metrics.max_penetration_m = metrics.max_penetration_m.max(m.max_penetration_m);
            metrics.max_penetrating_vertices = metrics.max_penetrating_vertices.max(m.penetrating_vertices);
            metrics.all_finite &= m.all_finite; metrics.max_velocity = metrics.max_velocity.max(m.max_velocity);
            metrics.mean_stretch_error = m.mean_stretch_error; metrics.penetrating_vertices = metrics.max_penetrating_vertices;
        }
        metrics
    }
    fn contact_features(&self) -> impl Iterator<Item = &[u32]> { self.stretch_edges.iter().map(|e| &e[..]).chain(self.weld.particle_triangles.iter().map(|t| &t[..])) }
    pub fn check_layer_clearance(&self, other: &Self, minimum_m: f32) -> bool {
        if !(minimum_m.is_finite() && minimum_m >= 0.) || self.positions.iter().chain(&other.positions).any(|v| !v.is_finite()) { return false; }
        self.layer_faces().all(|a| other.layer_faces().all(|b| separation(a,b,Vec3::ZERO,minimum_m).is_none()))
    }
    fn layer_faces(&self) -> impl Iterator<Item = [Vec3; 3]> + '_ {
        self.weld.particle_triangles.iter().map(|t| t.map(|i| self.positions[i as usize])).chain(self.positions.iter().map(|&p| [p; 3]))
    }
    pub fn scatter_to_mesh(&self) -> Vec<[f32; 3]> { self.weld.vertex_to_particle.iter().map(|&pid| self.positions[pid as usize].to_array()).collect() }
    pub fn measure_metrics(&self, colliders: &[BodyCollider]) -> NedoStepMetrics {
        let (mut max_pen,max_vel) = (0.0f32,self.velocities.iter().map(|v| v.length()).fold(0., f32::max));
        let all_finite = self.positions.iter().chain(&self.velocities).all(|p| p.is_finite());
        let vertices = self.weld.vertex_to_particle.iter().map(|&id| colliders.iter()
            .map(|c| -c.signed_distance_and_normal(self.positions[id as usize]).0).fold(0.0_f32, f32::max));
        let contacts = self.contact_features().map(|ids| colliders.iter()
            .filter_map(|c| interior_contact(&self.positions, ids, c)).map(|(sdf, _)| -sdf).fold(0.0_f32, f32::max));
        let pen_verts = vertices.chain(contacts).filter(|&depth| {
            max_pen = max_pen.max(depth); depth > 1e-5
        }).count();
        let mean_stretch_error = self.stretch_edges.iter().zip(&self.rest_edge_lengths)
            .map(|(&[i,j],r)| (self.positions[i as usize].distance(self.positions[j as usize])-r).abs()).sum::<f32>() / self.stretch_edges.len().max(1) as f32;
        NedoStepMetrics { max_penetration_m: max_pen, penetrating_vertices: pen_verts, max_penetrating_vertices: pen_verts, mean_stretch_error, max_velocity: max_vel, all_finite }
    }
    pub fn to_webgpu_payload(&self, colliders: &[BodyCollider]) -> TinyNedoWebGpuPayload {
        TinyNedoWebGpuPayload { garment_meshes: self.garment_meshes.clone(), rest_particles: self.rest_positions.iter().map(|p| p.to_array()).collect(),
            version: "1.0.0".into(), mesh_name: self.mesh_name.clone(), particle_count: self.positions.len() as u32,
            vertex_to_particle: self.weld.vertex_to_particle.clone(), particles: self.positions.iter().map(|p| p.to_array()).collect(),
            welded_seams: self.weld.welded_seams.clone(), stretch_edges: self.stretch_edges.clone(), rest_edge_lengths: self.rest_edge_lengths.clone(),
            bend_pairs: self.bend_pairs.clone(), pins: self.pins.clone(), fabric_params: self.fabric.params(),
            clearance_m: self.clearance_m, iterations: self.iterations, colliders: colliders.iter().map(BodyCollider::to_tiny_nedo).collect(),
        }
    }
}
#[derive(Debug, Clone)] pub struct SpringJointState { pub spec: SpringJointSpec, pub head_pos: Vec3, pub rest_dir: Vec3, pub bone_length: f32, pub current_tail: Vec3, pub prev_tail: Vec3 }
#[derive(Debug, Clone)] pub struct SpringChainState { pub name: String, pub kind: SpringChainKind, pub wind_scale: f32, pub joints: Vec<SpringJointState> }
#[derive(Debug, Clone)] pub struct JiggleZoneState { pub spec: JiggleZoneSpec, pub rest_pos: Vec3, pub offset: Vec3, pub velocity: Vec3 }
pub struct SpringBoneSolver { pub chains: Vec<SpringChainState>, pub jiggle_zones: Vec<JiggleZoneState> }
impl SpringBoneSolver {
    pub fn new(chains: &[SpringBoneChain], initial_positions: &HashMap<String, [f32; 3]>, jiggle_zones: &[JiggleZoneSpec]) -> Self {
        let chain_states = chains.iter().map(|chain| {
            let (mut joints, mut cursor) = (Vec::with_capacity(chain.joints.len()), Vec3::new(0.0, 1.5, -0.08));
            for (idx, j) in chain.joints.iter().enumerate() {
                let head = initial_positions.get(&j.bone_name).map(|p| Vec3::from_array(*p)).unwrap_or(cursor);
                let next_head = chain.joints.get(idx + 1).and_then(|nj| initial_positions.get(&nj.bone_name)).map(|p| Vec3::from_array(*p)).unwrap_or(head + Vec3::new(0.0, -0.12, 0.0));
                let (bone_length,rest_dir) = (next_head.distance(head).max(0.04),(next_head-head).normalize_or(Vec3::NEG_Y));
                cursor = head + rest_dir * bone_length;
                joints.push(SpringJointState { spec: j.clone(), head_pos: head, rest_dir, bone_length, current_tail: cursor, prev_tail: cursor });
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
                let (mut next,radius) = (j.current_tail + inertia + force * dt, j.spec.hit_radius.max(1e-4));
                for _ in 0..4 {
                    next = j.head_pos + (next - j.head_pos).normalize_or(j.rest_dir) * j.bone_length;
                    if !project_all_colliders(&mut next, radius, colliders) { break; }
                }
                let dir = (next - j.head_pos).normalize_or(j.rest_dir); let (u, v) = dir.any_orthonormal_pair();
                'angles: for ring in 0..=32 {
                    let (sin, cos) = (ring as f32 * std::f32::consts::PI / 32.).sin_cos();
                    for sector in 0..if ring == 0 { 1 } else { 32 } {
                        let (s, c) = (sector as f32 * std::f32::consts::TAU / 32.).sin_cos();
                        let p = j.head_pos + (dir * cos + (u * c + v * s) * sin) * j.bone_length;
                        if clear(p, radius, colliders) { next = p; break 'angles; }
                    }
                }
                j.prev_tail = j.current_tail; if next.is_finite() { j.current_tail = next; }
                parent_tail = Some(j.current_tail);
            }
        }
        for z in &mut self.jiggle_zones {
            let (k, c) = (z.spec.stiffness.max(0.1) * 40.0, z.spec.damping.clamp(0.05, 1.0) * 12.0);
            let accel = -k * z.offset - c * z.velocity + Vec3::new(0.0, -9.81 * z.spec.gravity_scale * 0.02, 0.0) + wind_v * 0.15;
            z.velocity += accel * dt; z.offset += z.velocity * dt;
            let (limit, len) = (z.spec.squash_limit.max(1e-4), z.offset.length());
            if len > limit {
                let n = z.offset / len; z.offset = n * limit;
                z.velocity -= n * z.velocity.dot(n).max(0.);
            }
        }
    }
    pub fn joint_tail_positions(&self) -> HashMap<String, [f32; 3]> {
        self.chains.iter().flat_map(|c| &c.joints).map(|j| (j.spec.bone_name.clone(), j.current_tail.to_array()))
            .chain(self.jiggle_zones.iter().map(|z| (z.spec.bone_name.clone(), (z.rest_pos + z.offset).to_array()))).collect()
    }
}
