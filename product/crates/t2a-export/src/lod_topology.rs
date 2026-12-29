use std::collections::HashMap;

use glam::{DMat4, DVec3};
use serde::Serialize;

pub(crate) const WELD_DISTANCE: f64 = 1.0e-5;
const DEGENERATE_AREA: f64 = 1.0e-10;
const ZERO_UV_AREA: f64 = 1.0e-12;
const INSIDE_OUT_VOLUME: f64 = -1.0e-9;
const UV_GRID: usize = 128;
// WHY(invariant): UV limits sit inside `asset_audit.py` (1.0e-12 area, 1.0 % overlap) so its f32 V flip cannot change a verdict.
const SLIVER_UV_AREA: f64 = 1.0e-8;
const UV_OVERLAP_LIMIT: f64 = 0.005;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LodDefectKind {
    ZFighting,
    InconsistentEdge,
    NonManifoldEdge,
    DegenerateFace,
    ZeroAreaUv,
    UvOverlap,
    InsideOutIsland,
    FloatingIsland,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LodDefect {
    pub(crate) kind: LodDefectKind,
    pub(crate) min: DVec3,
    pub(crate) max: DVec3,
    pub(crate) uv_object: Option<u32>,
}

impl LodDefect {
    pub(crate) fn around(kind: LodDefectKind, points: &[DVec3]) -> Self {
        let (min, max) = bounds_of(points.iter().copied());
        Self { kind, min, max, uv_object: None }
    }

    pub(crate) fn same_site(&self, other: &LodDefect, margin: f64) -> bool {
        let centre = |d: &LodDefect| (d.min + d.max) * 0.5;
        let holds = |d: &LodDefect, point: DVec3| d.overlaps(point, point, margin);
        let aligned = match self.kind {
            LodDefectKind::FloatingIsland => holds(self, centre(other)) && holds(other, centre(self)),
            _ => self.overlaps(other.min, other.max, margin),
        };
        self.kind == other.kind && self.uv_object == other.uv_object && aligned
    }

    pub(crate) fn overlaps(&self, min: DVec3, max: DVec3, margin: f64) -> bool {
        (self.min - margin).cmple(max).all() && (self.max + margin).cmpge(min).all()
    }
}

pub(crate) fn bounds_of(points: impl Iterator<Item = DVec3>) -> (DVec3, DVec3) {
    points.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)))
}

pub(crate) struct AuditPrim<'a> {
    pub(crate) object: u32,
    pub(crate) world: DMat4,
    pub(crate) positions: &'a [[f32; 3]],
    pub(crate) uvs: Option<&'a [[f32; 2]]>,
    pub(crate) indices: &'a [u32],
}

pub(crate) struct AuditTri {
    pub(crate) verts: [u32; 3],
    pub(crate) island: u32,
    pub(crate) normal: DVec3,
}

pub(crate) struct AuditIsland {
    pub(crate) min: DVec3,
    pub(crate) max: DVec3,
    pub(crate) verts: Vec<u32>,
    pub(crate) tris: Vec<u32>,
}

#[derive(Default)]
pub(crate) struct AuditScene {
    pub(crate) verts: Vec<DVec3>,
    pub(crate) tris: Vec<AuditTri>,
    pub(crate) islands: Vec<AuditIsland>,
    pub(crate) defects: Vec<LodDefect>,
}

impl AuditScene {
    pub(crate) fn corners(&self, tri: usize) -> [DVec3; 3] {
        self.tris[tri].verts.map(|v| self.verts[v as usize])
    }
}

struct DisjointSet {
    parent: Vec<u32>,
}

impl DisjointSet {
    fn new(len: usize) -> Self {
        Self { parent: (0..len as u32).collect() }
    }

    fn find(&mut self, mut item: u32) -> u32 {
        while self.parent[item as usize] != item {
            let grand = self.parent[self.parent[item as usize] as usize];
            self.parent[item as usize] = grand;
            item = grand;
        }
        item
    }

    fn union(&mut self, a: u32, b: u32) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.parent[ra.max(rb) as usize] = ra.min(rb);
        }
    }
}

fn weld_cell(point: DVec3) -> (i64, i64, i64) {
    let scaled = (point / WELD_DISTANCE).floor();
    (scaled.x as i64, scaled.y as i64, scaled.z as i64)
}

fn weld_positions(points: &[DVec3]) -> Vec<u32> {
    let mut cells: HashMap<(i64, i64, i64), Vec<u32>> = HashMap::new();
    for (idx, &point) in points.iter().enumerate() {
        cells.entry(weld_cell(point)).or_default().push(idx as u32);
    }
    let mut sets = DisjointSet::new(points.len());
    for (idx, &point) in points.iter().enumerate() {
        let (cx, cy, cz) = weld_cell(point);
        for (dx, dy, dz) in (-1..=1).flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| (x, y, z)))) {
            for &other in cells.get(&(cx + dx, cy + dy, cz + dz)).into_iter().flatten() {
                if (other as usize) < idx && points[other as usize].distance(point) <= WELD_DISTANCE {
                    sets.union(other, idx as u32);
                }
            }
        }
    }
    (0..points.len() as u32).map(|idx| sets.find(idx)).collect()
}

fn triangle_area(corners: [DVec3; 3]) -> f64 {
    (corners[1] - corners[0]).cross(corners[2] - corners[0]).length() * 0.5
}

fn uv_doubled_area(uv: [[f32; 2]; 3]) -> f64 {
    (0..3)
        .map(|i| {
            let (a, b) = (uv[i], uv[(i + 1) % 3]);
            f64::from(a[0]) * f64::from(b[1]) - f64::from(b[0]) * f64::from(a[1])
        })
        .sum()
}

fn uv_cells_inside(uv: [[f32; 2]; 3], mut visit: impl FnMut(usize)) {
    let pts = uv.map(|p| [f64::from(p[0]), f64::from(p[1])]);
    let span = |axis: usize| {
        let lo = pts.iter().map(|p| p[axis]).fold(f64::INFINITY, f64::min);
        let hi = pts.iter().map(|p| p[axis]).fold(f64::NEG_INFINITY, f64::max);
        let first = ((lo * UV_GRID as f64) as i64).max(0) as usize;
        let last = (((hi * UV_GRID as f64) as i64) + 1).clamp(0, UV_GRID as i64) as usize;
        first..last
    };
    for x in span(0) {
        for y in span(1) {
            let (cx, cy) = ((x as f64 + 0.5) / UV_GRID as f64, (y as f64 + 0.5) / UV_GRID as f64);
            let side = |k: usize| {
                let (a, b) = (pts[k], pts[(k + 1) % 3]);
                (b[0] - a[0]) * (cy - a[1]) - (b[1] - a[1]) * (cx - a[0])
            };
            let d = [side(0), side(1), side(2)];
            if d.iter().all(|&v| v > ZERO_UV_AREA) || d.iter().all(|&v| v < -ZERO_UV_AREA) {
                visit(x * UV_GRID + y);
            }
        }
    }
}

fn audit_uv_overlap(object: u32, faces: &[[[f32; 2]; 3]], defects: &mut Vec<LodDefect>) {
    let mut cover = vec![0u8; UV_GRID * UV_GRID];
    for uv in faces {
        uv_cells_inside(*uv, |cell| cover[cell] = cover[cell].saturating_add(1));
    }
    let used = cover.iter().filter(|&&c| c > 0).count();
    let overlapped = cover.iter().filter(|&&c| c > 1).count();
    if (overlapped as f64) <= UV_OVERLAP_LIMIT * used as f64 {
        return;
    }
    for cell in (0..cover.len()).filter(|&cell| cover[cell] > 1) {
        let corner = DVec3::new((cell / UV_GRID) as f64, (cell % UV_GRID) as f64, 0.0) / UV_GRID as f64;
        let max = corner + DVec3::new(1.0, 1.0, 0.0) / UV_GRID as f64;
        defects.push(LodDefect { kind: LodDefectKind::UvOverlap, min: corner, max, uv_object: Some(object) });
    }
}

struct ObjectMesh {
    points: Vec<DVec3>,
    faces: Vec<[u32; 3]>,
}

fn load_object(prims: &[AuditPrim<'_>], defects: &mut Vec<LodDefect>) -> ObjectMesh {
    let mut points = Vec::new();
    let mut raw_faces = Vec::new();
    let mut uv_faces = Vec::new();
    for prim in prims {
        let base = points.len() as u32;
        points.extend(prim.positions.iter().map(|p| prim.world.transform_point3(DVec3::from(p.map(f64::from)))));
        for tri in prim.indices.as_chunks::<3>().0 {
            let face = [base + tri[0], base + tri[1], base + tri[2]];
            let corners = face.map(|v| points[v as usize]);
            let uv = prim.uvs.map(|uvs| [tri[0], tri[1], tri[2]].map(|v| uvs[v as usize]));
            let flat_uv = uv.is_some_and(|uv| uv_doubled_area(uv).abs() < ZERO_UV_AREA);
            let sliver_uv = uv.is_some_and(|uv| {
                let flipped = uv.map(|p| [p[0], 1.0 - p[1]]);
                uv_doubled_area(uv).abs().min(uv_doubled_area(flipped).abs()) < SLIVER_UV_AREA
            });
            if let Some(uv) = uv.filter(|_| sliver_uv && triangle_area(corners) > DEGENERATE_AREA) {
                let uv_points = uv.map(|p| DVec3::new(f64::from(p[0]), f64::from(p[1]), 0.0));
                let site = LodDefect::around(LodDefectKind::ZeroAreaUv, &uv_points);
                defects.push(LodDefect { uv_object: Some(prim.object), ..site });
            }
            uv_faces.extend(uv.filter(|_| !flat_uv));
            raw_faces.push(face);
        }
    }
    if let Some(first) = prims.first() {
        audit_uv_overlap(first.object, &uv_faces, defects);
    }
    let weld = weld_positions(&points);
    let mut compact: HashMap<u32, u32> = HashMap::new();
    let mut welded_points = Vec::new();
    let mut faces = Vec::with_capacity(raw_faces.len());
    for face in raw_faces {
        let mapped = face.map(|v| {
            let root = weld[v as usize];
            *compact.entry(root).or_insert_with(|| {
                welded_points.push(points[root as usize]);
                welded_points.len() as u32 - 1
            })
        });
        if mapped[0] != mapped[1] && mapped[1] != mapped[2] && mapped[2] != mapped[0] {
            faces.push(mapped);
        }
    }
    ObjectMesh { points: welded_points, faces }
}

fn audit_object_edges(mesh: &ObjectMesh, defects: &mut Vec<LodDefect>) -> HashMap<(u32, u32), u32> {
    let mut directed: HashMap<(u32, u32), u32> = HashMap::new();
    let mut undirected: HashMap<(u32, u32), u32> = HashMap::new();
    for face in &mesh.faces {
        let corners = face.map(|v| mesh.points[v as usize]);
        if triangle_area(corners) < DEGENERATE_AREA {
            defects.push(LodDefect::around(LodDefectKind::DegenerateFace, &corners));
        }
        for i in 0..3 {
            let (a, b) = (face[i], face[(i + 1) % 3]);
            *directed.entry((a, b)).or_default() += 1;
            *undirected.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let edge_points = |edge: &(u32, u32)| [mesh.points[edge.0 as usize], mesh.points[edge.1 as usize]];
    for (edge, _) in directed.iter().filter(|(_, &uses)| uses > 1) {
        defects.push(LodDefect::around(LodDefectKind::InconsistentEdge, &edge_points(edge)));
    }
    for (edge, _) in undirected.iter().filter(|(_, &uses)| uses > 2) {
        defects.push(LodDefect::around(LodDefectKind::NonManifoldEdge, &edge_points(edge)));
    }
    undirected
}

fn append_object(scene: &mut AuditScene, mesh: &ObjectMesh, edge_uses: &HashMap<(u32, u32), u32>) {
    let mut sets = DisjointSet::new(mesh.points.len());
    for face in &mesh.faces {
        sets.union(face[0], face[1]);
        sets.union(face[1], face[2]);
    }
    let vert_base = scene.verts.len() as u32;
    let island_base = scene.islands.len();
    let mut island_of_root: HashMap<u32, usize> = HashMap::new();
    let mut vert_island = Vec::with_capacity(mesh.points.len());
    for (idx, &point) in mesh.points.iter().enumerate() {
        let root = sets.find(idx as u32);
        let island = *island_of_root.entry(root).or_insert_with(|| {
            scene.islands.push(AuditIsland { min: point, max: point, verts: Vec::new(), tris: Vec::new() });
            scene.islands.len() - 1
        });
        let record = &mut scene.islands[island];
        record.min = record.min.min(point);
        record.max = record.max.max(point);
        record.verts.push(vert_base + idx as u32);
        vert_island.push(island);
    }
    scene.verts.extend_from_slice(&mesh.points);

    let island_count = scene.islands.len() - island_base;
    let mut closed = vec![true; island_count];
    for (edge, &uses) in edge_uses {
        if uses != 2 {
            closed[vert_island[edge.0 as usize] - island_base] = false;
        }
    }
    let mut volume = vec![0.0f64; island_count];
    for face in &mesh.faces {
        let island = vert_island[face[0] as usize];
        let origin = mesh.points[scene.islands[island].verts[0] as usize - vert_base as usize];
        let [a, b, c] = face.map(|v| mesh.points[v as usize] - origin);
        volume[island - island_base] += a.dot(b.cross(c)) / 6.0;
        let normal = (b - a).cross(c - a).normalize_or_zero();
        scene.islands[island].tris.push(scene.tris.len() as u32);
        scene.tris.push(AuditTri { verts: face.map(|v| vert_base + v), island: island as u32, normal });
    }
    for local in 0..island_count {
        if closed[local] && volume[local] < INSIDE_OUT_VOLUME {
            let island = &scene.islands[island_base + local];
            scene.defects.push(LodDefect::around(LodDefectKind::InsideOutIsland, &[island.min, island.max]));
        }
    }
}

pub(crate) fn build_audit_scene(prims: &[AuditPrim<'_>]) -> AuditScene {
    let mut scene = AuditScene::default();
    let mut start = 0usize;
    while start < prims.len() {
        let object = prims[start].object;
        let end = start + prims[start..].iter().take_while(|p| p.object == object).count();
        let mut defects = Vec::new();
        let mesh = load_object(&prims[start..end], &mut defects);
        let edge_uses = audit_object_edges(&mesh, &mut defects);
        scene.defects.append(&mut defects);
        append_object(&mut scene, &mesh, &edge_uses);
        start = end;
    }
    scene
}
