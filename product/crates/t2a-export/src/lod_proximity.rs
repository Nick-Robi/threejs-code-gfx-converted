use std::collections::{HashMap, HashSet};

use glam::DVec3;

use crate::lod_topology::{bounds_of, AuditScene, LodDefect, LodDefectKind};

// WHY(invariant): limits sit inside `asset_audit.py` (eps 1.0e-3, dot 0.999, tol 2.0e-3) so a native pass keeps headroom.
pub(crate) const Z_FIGHT_DISTANCE: f64 = 1.15e-3;
const Z_FIGHT_PARALLEL_DOT: f64 = 0.9985;
const TOUCH_DISTANCE: f64 = 1.7e-3;
const MAX_CELLS_PER_TRIANGLE: i64 = 512;

type Cell = (i32, i32, i32);

struct TriGrid {
    cell_size: f64,
    cells: HashMap<Cell, Vec<u32>>,
    oversized: Vec<u32>,
}

impl TriGrid {
    fn cell_of(&self, point: DVec3) -> Cell {
        let scaled = (point / self.cell_size).floor();
        (scaled.x as i32, scaled.y as i32, scaled.z as i32)
    }

    fn build(scene: &AuditScene) -> Self {
        let extent_sum: f64 = (0..scene.tris.len())
            .map(|t| {
                let (lo, hi) = bounds_of(scene.corners(t).into_iter());
                (hi - lo).max_element()
            })
            .sum();
        let mean_extent = extent_sum / scene.tris.len().max(1) as f64;
        let mut grid = Self {
            cell_size: (mean_extent * 2.0).max(Z_FIGHT_DISTANCE * 4.0),
            cells: HashMap::new(),
            oversized: Vec::new(),
        };
        for tri in 0..scene.tris.len() {
            let (lo, hi) = bounds_of(scene.corners(tri).into_iter());
            let (a, b) = (grid.cell_of(lo), grid.cell_of(hi));
            let span = i64::from(b.0 - a.0 + 1) * i64::from(b.1 - a.1 + 1) * i64::from(b.2 - a.2 + 1);
            if span > MAX_CELLS_PER_TRIANGLE {
                grid.oversized.push(tri as u32);
                continue;
            }
            for cell in cells_between(a, b) {
                grid.cells.entry(cell).or_default().push(tri as u32);
            }
        }
        grid
    }

    fn candidates(&self, lo: DVec3, hi: DVec3, out: &mut Vec<u32>) {
        out.clear();
        out.extend_from_slice(&self.oversized);
        for cell in cells_between(self.cell_of(lo), self.cell_of(hi)) {
            out.extend(self.cells.get(&cell).into_iter().flatten());
        }
        out.sort_unstable();
        out.dedup();
    }
}

fn cells_between(a: Cell, b: Cell) -> impl Iterator<Item = Cell> {
    (a.0..=b.0).flat_map(move |x| (a.1..=b.1).flat_map(move |y| (a.2..=b.2).map(move |z| (x, y, z))))
}

fn closest_point_on_triangle(p: DVec3, [a, b, c]: [DVec3; 3]) -> DVec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let denom = 1.0 / (va + vb + vc);
    a + ab * (vb * denom) + ac * (vc * denom)
}

fn ray_hits_triangle(origin: DVec3, dir: DVec3, [a, b, c]: [DVec3; 3]) -> Option<f64> {
    let (e1, e2) = (b - a, c - a);
    let pvec = dir.cross(e2);
    let det = e1.dot(pvec);
    if det.abs() < 1.0e-18 {
        return None;
    }
    let tvec = origin - a;
    let u = tvec.dot(pvec) / det;
    let qvec = tvec.cross(e1);
    let v = dir.dot(qvec) / det;
    (u >= 0.0 && v >= 0.0 && u + v <= 1.0).then(|| e2.dot(qvec) / det)
}

fn triangles_intersect(first: [DVec3; 3], second: [DVec3; 3]) -> bool {
    let crosses = |tri: [DVec3; 3], other: [DVec3; 3]| {
        (0..3).any(|i| {
            let (from, to) = (tri[i], tri[(i + 1) % 3]);
            ray_hits_triangle(from, to - from, other).is_some_and(|t| (0.0..=1.0).contains(&t))
        })
    };
    crosses(first, second) || crosses(second, first)
}

fn find_z_fighting(scene: &AuditScene, grid: &TriGrid, defects: &mut Vec<LodDefect>) {
    let mut seen: HashSet<(u32, u32)> = HashSet::new();
    let mut nearby = Vec::new();
    for (ti, tri) in scene.tris.iter().enumerate() {
        if tri.normal.length_squared() < 0.25 {
            continue;
        }
        let corners = scene.corners(ti);
        let centre = (corners[0] + corners[1] + corners[2]) / 3.0;
        let samples = [centre, centre.lerp(corners[0], 0.6), centre.lerp(corners[1], 0.6), centre.lerp(corners[2], 0.6)];
        let (lo, hi) = bounds_of(corners.into_iter());
        grid.candidates(lo - Z_FIGHT_DISTANCE, hi + Z_FIGHT_DISTANCE, &mut nearby);
        for &tj in &nearby {
            let other = &scene.tris[tj as usize];
            let pair = (tj.min(ti as u32), tj.max(ti as u32));
            if tj as usize == ti
                || seen.contains(&pair)
                || tri.normal.dot(other.normal) < Z_FIGHT_PARALLEL_DOT
                || tri.verts.iter().any(|v| other.verts.contains(v))
            {
                continue;
            }
            let other_corners = scene.corners(tj as usize);
            let fighting: Vec<DVec3> = samples
                .into_iter()
                .filter(|&pt| {
                    let near = closest_point_on_triangle(pt, other_corners).distance(pt) <= Z_FIGHT_DISTANCE;
                    let on_plane = pt - other.normal * other.normal.dot(pt - other_corners[0]);
                    near && (0..3).all(|i| {
                        let (u, v) = (other_corners[i], other_corners[(i + 1) % 3]);
                        (v - u).cross(on_plane - u).dot(other.normal) >= -1.0e-9
                    })
                })
                .collect();
            if !fighting.is_empty() {
                seen.insert(pair);
                defects.push(LodDefect::around(LodDefectKind::ZFighting, &fighting));
            }
        }
    }
}

fn island_touches_another(scene: &AuditScene, grid: &TriGrid, island_idx: usize, nearby: &mut Vec<u32>) -> bool {
    let island = &scene.islands[island_idx];
    let foreign = |tj: u32| scene.tris[tj as usize].island as usize != island_idx;
    for &vert in &island.verts {
        let point = scene.verts[vert as usize];
        grid.candidates(point - TOUCH_DISTANCE, point + TOUCH_DISTANCE, nearby);
        let close = |tj: u32| closest_point_on_triangle(point, scene.corners(tj as usize)).distance(point) <= TOUCH_DISTANCE;
        if nearby.iter().any(|&tj| foreign(tj) && close(tj)) {
            return true;
        }
    }
    for &tri in &island.tris {
        let corners = scene.corners(tri as usize);
        let (lo, hi) = bounds_of(corners.into_iter());
        grid.candidates(lo, hi, nearby);
        if nearby.iter().any(|&tj| foreign(tj) && triangles_intersect(corners, scene.corners(tj as usize))) {
            return true;
        }
    }
    false
}

fn find_floating_islands(scene: &AuditScene, grid: &TriGrid, defects: &mut Vec<LodDefect>) {
    let size = |idx: usize| (scene.islands[idx].max - scene.islands[idx].min).length();
    let Some(biggest) = (0..scene.islands.len()).max_by(|&a, &b| size(a).total_cmp(&size(b))) else {
        return;
    };
    let mut nearby = Vec::new();
    for idx in (0..scene.islands.len()).filter(|&idx| idx != biggest) {
        let island = &scene.islands[idx];
        // WHY(invariant): `asset_audit.py` ray parity for enclosed islands is edge-fragile; a detached island counts unless the source has it.
        if !island.tris.is_empty() && !island_touches_another(scene, grid, idx, &mut nearby) {
            defects.push(LodDefect::around(LodDefectKind::FloatingIsland, &[island.min, island.max]));
        }
    }
}

pub(crate) struct ProximityIndex<'a> {
    scene: &'a AuditScene,
    grid: TriGrid,
}

impl<'a> ProximityIndex<'a> {
    pub(crate) fn new(scene: &'a AuditScene) -> Self {
        Self { scene, grid: TriGrid::build(scene) }
    }

    pub(crate) fn defects(&self) -> Vec<LodDefect> {
        let mut defects = Vec::new();
        if !self.scene.tris.is_empty() {
            find_z_fighting(self.scene, &self.grid, &mut defects);
            find_floating_islands(self.scene, &self.grid, &mut defects);
        }
        defects
    }

    pub(crate) fn contact_sites(&self, min: DVec3, max: DVec3) -> Vec<LodDefect> {
        let mut nearby = Vec::new();
        let mut sites = Vec::new();
        for island in &self.scene.islands {
            if !(island.min - TOUCH_DISTANCE).cmple(max).all() || !(island.max + TOUCH_DISTANCE).cmpge(min).all() {
                continue;
            }
            for &vert in &island.verts {
                let point = self.scene.verts[vert as usize];
                if !(point.cmpge(min - TOUCH_DISTANCE).all() && point.cmple(max + TOUCH_DISTANCE).all()) {
                    continue;
                }
                self.grid.candidates(point - TOUCH_DISTANCE, point + TOUCH_DISTANCE, &mut nearby);
                let touches = nearby.iter().any(|&tj| {
                    let other = &self.scene.tris[tj as usize];
                    !std::ptr::eq(&self.scene.islands[other.island as usize], island)
                        && closest_point_on_triangle(point, self.scene.corners(tj as usize)).distance(point) <= TOUCH_DISTANCE
                });
                if touches {
                    let reach = DVec3::splat(TOUCH_DISTANCE);
                    sites.push(LodDefect::around(LodDefectKind::FloatingIsland, &[point - reach, point + reach]));
                }
            }
        }
        sites
    }
}
