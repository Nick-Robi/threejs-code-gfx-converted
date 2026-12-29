use std::collections::BTreeSet;

use glam::Vec3 as GVec3;

use crate::mesh_math::{build_position_weld_ids, MIN_TRIANGLE_AREA};

pub(crate) struct TriAdjacency {
    pub(crate) offsets: Vec<u32>,
    pub(crate) neighbors: Vec<u32>,
}

pub(crate) fn build_triangle_adjacency(positions: &[f32], indices: &[u32]) -> TriAdjacency {
    let fcount = indices.len() / 3;
    let (weld, _) = build_position_weld_ids(positions);
    let mut edges: Vec<(u64, u32)> = Vec::with_capacity(fcount * 3);
    for f in 0..fcount {
        let tri = [
            weld[indices[f * 3] as usize],
            weld[indices[f * 3 + 1] as usize],
            weld[indices[f * 3 + 2] as usize],
        ];
        for e in 0..3 {
            let (a, b) = (tri[e], tri[(e + 1) % 3]);
            if a == b {
                continue;
            }
            let (lo, hi) = if a < b { (a, b) } else { (b, a) };
            edges.push(((u64::from(lo) << 32) | u64::from(hi), f as u32));
        }
    }
    edges.sort_unstable_by_key(|e| e.0);

    let mut pairs: Vec<(u32, u32)> = Vec::with_capacity(fcount * 3);
    let mut counts = vec![0u32; fcount];
    let mut i = 0;
    while i < edges.len() {
        let key = edges[i].0;
        let mut j = i + 1;
        while j < edges.len() && edges[j].0 == key {
            j += 1;
        }
        let end = j.min(i + 4);
        for p in i..end {
            let f0 = edges[p].1;
            for item in &edges[p + 1..end] {
                let f1 = item.1;
                if f0 != f1 {
                    pairs.push((f0, f1));
                    pairs.push((f1, f0));
                    counts[f0 as usize] += 1;
                    counts[f1 as usize] += 1;
                }
            }
        }
        i = j;
    }

    let mut offsets = vec![0u32; fcount + 1];
    for f in 0..fcount {
        offsets[f + 1] = offsets[f] + counts[f];
    }
    let mut cursor = offsets[..fcount].to_vec();
    let mut neighbors = vec![0u32; offsets[fcount] as usize];
    for (a, b) in pairs {
        let pos = cursor[a as usize] as usize;
        neighbors[pos] = b;
        cursor[a as usize] += 1;
    }
    TriAdjacency { offsets, neighbors }
}

pub(crate) fn absorb_tiny_charts(
    charts: &mut Vec<Vec<u32>>,
    face_normals: &[GVec3],
    face_areas: &[f32],
    adj: &TriAdjacency,
) {
    if charts.len() <= 1 {
        return;
    }
    let fcount = face_normals.len();
    let mut face_chart = vec![0usize; fcount];
    let mut mean_n: Vec<GVec3> = Vec::with_capacity(charts.len());
    for (cid, tris) in charts.iter().enumerate() {
        let mut acc = GVec3::ZERO;
        for &f in tris {
            face_chart[f as usize] = cid;
            acc += face_normals[f as usize] * face_areas[f as usize].max(MIN_TRIANGLE_AREA);
        }
        mean_n.push(acc.normalize_or_zero());
    }

    let mut neighbors = BTreeSet::new();
    for cid in 0..charts.len() {
        if charts[cid].is_empty() || charts[cid].len() > 16 {
            continue;
        }
        neighbors.clear();
        for &f in &charts[cid] {
            let start = adj.offsets[f as usize] as usize;
            let end = adj.offsets[f as usize + 1] as usize;
            for &nbr in &adj.neighbors[start..end] {
                let ncid = face_chart[nbr as usize];
                if ncid != cid && !charts[ncid].is_empty() {
                    neighbors.insert(ncid);
                }
            }
        }
        let mut best_target: Option<(usize, f32)> = None;
        for &ncid in &neighbors {
            let target_n = mean_n[ncid];
            if target_n.length_squared() < 0.25 {
                continue;
            }
            let min_dot = charts[cid]
                .iter()
                .map(|&f| face_normals[f as usize].dot(target_n))
                .fold(1.0f32, f32::min);
            if min_dot >= 0.45 {
                let score = mean_n[cid].dot(target_n);
                if best_target.is_none_or(|(_, s)| score > s) {
                    best_target = Some((ncid, score));
                }
            }
        }
        if let Some((target, _)) = best_target {
            let moved = std::mem::take(&mut charts[cid]);
            for &f in &moved {
                face_chart[f as usize] = target;
            }
            charts[target].extend(moved);
            let mut acc = GVec3::ZERO;
            for &f in &charts[target] {
                acc += face_normals[f as usize] * face_areas[f as usize].max(MIN_TRIANGLE_AREA);
            }
            mean_n[target] = acc.normalize_or_zero();
        }
    }
    charts.retain(|c| !c.is_empty());
}

#[test]
fn equal_scores_choose_the_lowest_chart_id() {
    let mut offsets = vec![0; 36];
    offsets[35] = 2;
    let adj = TriAdjacency { offsets, neighbors: vec![17, 0] };
    for _ in 0..64 {
        let mut charts = vec![(0..17).collect(), (17..34).collect(), vec![34]];
        absorb_tiny_charts(&mut charts, &[GVec3::Z; 35], &[1.; 35], &adj);
        assert_eq!(charts[0].last(), Some(&34));
    }
}
