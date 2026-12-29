#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PackRectInput {
    pub id: usize,
    pub metric_w: f32,
    pub metric_h: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PackOptions {
    pub atlas_width: u32,
    pub atlas_height: u32,
    pub padding_px: u32,
    pub block_align: u32,
    pub allow_rotate: bool,
}

impl Default for PackOptions {
    fn default() -> Self {
        Self {
            atlas_width: 2048,
            atlas_height: 2048,
            padding_px: 4,
            block_align: 4,
            allow_rotate: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PackedChartRect {
    pub id: usize,
    pub u_min: f32,
    pub v_min: f32,
    pub u_max: f32,
    pub v_max: f32,
    pub px_x: u32,
    pub px_y: u32,
    pub px_w: u32,
    pub px_h: u32,
    pub rotated: bool,
}

impl PackedChartRect {
    fn zero() -> Self {
        Self { id: 0, u_min: 0.0, v_min: 0.0, u_max: 0.0, v_max: 0.0, px_x: 0, px_y: 0, px_w: 0, px_h: 0, rotated: false }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PackResult {
    pub rects: Vec<PackedChartRect>,
    pub scale_px_per_unit: f32,
    pub fill_ratio: f32,
    pub effective_padding_px: u32,
    pub overlapping_pairs: usize,
}

#[derive(Debug, Clone, Copy)]
struct SkyNode {
    x: u32,
    y: u32,
    w: u32,
}

#[derive(Debug, Clone, Copy)]
struct PlacedCell {
    id: usize,
    x: u32,
    y: u32,
    content_w: u32,
    content_h: u32,
    rotated: bool,
}

fn align_up(value: u32, align: u32) -> u32 {
    if align <= 1 {
        return value;
    }
    let rem = value % align;
    if rem == 0 { value } else { value.saturating_add(align - rem) }
}

fn skyline_fit_y(nodes: &[SkyNode], start: usize, req_w: u32, atlas_w: u32) -> Option<(u32, u64)> {
    if nodes[start].x.saturating_add(req_w) > atlas_w {
        return None;
    }
    let mut left = req_w;
    let mut i = start;
    let mut max_y = nodes[start].y;
    while left > 0 {
        if i >= nodes.len() {
            return None;
        }
        max_y = max_y.max(nodes[i].y);
        if nodes[i].w >= left {
            break;
        }
        left -= nodes[i].w;
        i += 1;
    }
    let mut left_w = req_w;
    let mut j = start;
    let mut wasted = 0u64;
    while left_w > 0 && j < nodes.len() {
        let span = nodes[j].w.min(left_w);
        wasted += u64::from(max_y.saturating_sub(nodes[j].y)) * u64::from(span);
        left_w -= span;
        j += 1;
    }
    Some((max_y, wasted))
}

fn insert_skyline_node(nodes: &mut Vec<SkyNode>, idx: usize, new_node: SkyNode) {
    nodes.insert(idx, new_node);
    let i = idx + 1;
    while i < nodes.len() {
        let prev_end = nodes[i - 1].x + nodes[i - 1].w;
        if nodes[i].x < prev_end {
            let shrink = prev_end - nodes[i].x;
            if nodes[i].w <= shrink {
                nodes.remove(i);
            } else {
                nodes[i].x += shrink;
                nodes[i].w -= shrink;
                break;
            }
        } else {
            break;
        }
    }
    let mut m = 0;
    while m + 1 < nodes.len() {
        if nodes[m].y == nodes[m + 1].y {
            nodes[m].w += nodes[m + 1].w;
            nodes.remove(m + 1);
        } else {
            m += 1;
        }
    }
}

fn run_skyline_pass(
    items: &[(usize, u32, u32, u32, u32)],
    atlas_w: u32,
    atlas_h: u32,
    allow_rotate: bool,
) -> Option<Vec<PlacedCell>> {
    let mut skyline = vec![SkyNode { x: 0, y: 0, w: atlas_w }];
    let mut placed = Vec::with_capacity(items.len());
    for &(id, cw, ch, aw, ah) in items {
        let mut best: Option<(u32, u64, u32, usize, u32, u32, bool)> = None;
        for idx in 0..skyline.len() {
            if let Some((y, waste)) = skyline_fit_y(&skyline, idx, aw, atlas_w) {
                let top = y.saturating_add(ah);
                if top <= atlas_h {
                    let c = (top, waste, skyline[idx].x, idx, aw, ah, false);
                    if best.is_none_or(|b| (c.0, c.1, c.2) < (b.0, b.1, b.2)) {
                        best = Some(c);
                    }
                }
            }
            if allow_rotate && aw != ah {
                if let Some((y, waste)) = skyline_fit_y(&skyline, idx, ah, atlas_w) {
                    let top = y.saturating_add(aw);
                    if top <= atlas_h {
                        let c = (top, waste, skyline[idx].x, idx, ah, aw, true);
                        if best.is_none_or(|b| (c.0, c.1, c.2) < (b.0, b.1, b.2)) {
                            best = Some(c);
                        }
                    }
                }
            }
        }
        let (top, _, bx, bidx, bw, bh, rotated) = best?;
        insert_skyline_node(&mut skyline, bidx, SkyNode { x: bx, y: top, w: bw });
        let (content_w, content_h) = if rotated { (ch, cw) } else { (cw, ch) };
        placed.push(PlacedCell { id, x: bx, y: top - bh, content_w, content_h, rotated });
    }
    Some(placed)
}

fn try_pack_skyline(
    inputs: &[PackRectInput],
    scale: f32,
    atlas_w: u32,
    atlas_h: u32,
    pad: u32,
    block_align: u32,
    allow_rotate: bool,
) -> Option<Vec<PlacedCell>> {
    let mut items: Vec<(usize, u32, u32, u32, u32)> = Vec::with_capacity(inputs.len());
    for inp in inputs {
        let cw = (inp.metric_w * scale).ceil().max(1.0) as u32;
        let ch = (inp.metric_h * scale).ceil().max(1.0) as u32;
        let aw = align_up(cw.saturating_add(pad), block_align);
        let ah = align_up(ch.saturating_add(pad), block_align);
        let fits_norm = aw <= atlas_w && ah <= atlas_h;
        let fits_rot = allow_rotate && ah <= atlas_w && aw <= atlas_h;
        if !fits_norm && !fits_rot {
            return None;
        }
        items.push((inp.id, cw, ch, aw, ah));
    }

    let heuristics = [
        |a: &(usize, u32, u32, u32, u32), b: &(usize, u32, u32, u32, u32)| {
            b.3.max(b.4)
                .cmp(&a.3.max(a.4))
                .then_with(|| (u64::from(b.3) * u64::from(b.4)).cmp(&(u64::from(a.3) * u64::from(a.4))))
                .then_with(|| a.0.cmp(&b.0))
        },
        |a: &(usize, u32, u32, u32, u32), b: &(usize, u32, u32, u32, u32)| {
            (u64::from(b.3) * u64::from(b.4))
                .cmp(&(u64::from(a.3) * u64::from(a.4)))
                .then_with(|| b.3.max(b.4).cmp(&a.3.max(a.4)))
                .then_with(|| a.0.cmp(&b.0))
        },
        |a: &(usize, u32, u32, u32, u32), b: &(usize, u32, u32, u32, u32)| {
            b.4.cmp(&a.4)
                .then_with(|| b.3.cmp(&a.3))
                .then_with(|| a.0.cmp(&b.0))
        },
        |a: &(usize, u32, u32, u32, u32), b: &(usize, u32, u32, u32, u32)| {
            b.3.cmp(&a.3)
                .then_with(|| b.4.cmp(&a.4))
                .then_with(|| a.0.cmp(&b.0))
        },
    ];
    for sort_fn in heuristics {
        items.sort_unstable_by(sort_fn);
        if let Some(placed) = run_skyline_pass(&items, atlas_w, atlas_h, allow_rotate) {
            return Some(placed);
        }
    }
    None
}

pub fn count_overlapping_rects(rects: &[PackedChartRect]) -> usize {
    if rects.len() <= 1 {
        return 0;
    }
    let mut order: Vec<usize> = (0..rects.len()).collect();
    order.sort_unstable_by(|&a, &b| rects[a].u_min.total_cmp(&rects[b].u_min));
    let eps = 1.0e-7f32;
    let mut overlaps = 0usize;
    for i in 0..order.len() {
        let a = rects[order[i]];
        for &j_idx in &order[i + 1..] {
            let b = rects[j_idx];
            if b.u_min >= a.u_max - eps {
                break;
            }
            if b.v_min < a.v_max - eps && a.v_min < b.v_max - eps {
                overlaps += 1;
            }
        }
    }
    overlaps
}

fn finalize_packed(
    placed: Vec<PlacedCell>,
    count: usize,
    atlas_w: u32,
    atlas_h: u32,
    pad: u32,
    scale: f32,
) -> PackResult {
    let pad_l = if pad > 0 { (pad / 2).max(1) } else { 0 };
    let inv_w = 1.0 / atlas_w as f32;
    let inv_h = 1.0 / atlas_h as f32;
    let mut rects = vec![PackedChartRect::zero(); count];
    let mut used_area = 0.0f64;
    for cell in placed {
        let px_x = cell.x.saturating_add(pad_l).min(atlas_w.saturating_sub(1));
        let px_y = cell.y.saturating_add(pad_l).min(atlas_h.saturating_sub(1));
        let px_w = cell.content_w.min(atlas_w.saturating_sub(px_x).max(1));
        let px_h = cell.content_h.min(atlas_h.saturating_sub(px_y).max(1));
        used_area += f64::from(px_w) * f64::from(px_h);
        rects[cell.id] = PackedChartRect {
            id: cell.id,
            u_min: px_x as f32 * inv_w,
            v_min: px_y as f32 * inv_h,
            u_max: (px_x + px_w) as f32 * inv_w,
            v_max: (px_y + px_h) as f32 * inv_h,
            px_x, px_y, px_w, px_h, rotated: cell.rotated,
        };
    }
    let total_area = (f64::from(atlas_w) * f64::from(atlas_h)).max(1.0);
    let overlapping_pairs = count_overlapping_rects(&rects);
    PackResult {
        rects, scale_px_per_unit: scale,
        fill_ratio: (used_area / total_area).clamp(0.0, 1.0) as f32,
        effective_padding_px: pad, overlapping_pairs,
    }
}

fn fallback_grid_pack(inputs: &[PackRectInput], atlas_w: u32, atlas_h: u32) -> PackResult {
    let cols = (inputs.len().max(1) as f64).sqrt().ceil() as u32;
    let rows = (inputs.len().max(1) as u32).div_ceil(cols).max(1);
    let cell_w = 1.0 / cols as f32;
    let cell_h = 1.0 / rows as f32;
    let inset_u = (cell_w * 0.05).min(1.0 / atlas_w.max(1) as f32);
    let inset_v = (cell_h * 0.05).min(1.0 / atlas_h.max(1) as f32);
    let rects: Vec<PackedChartRect> = inputs
        .iter()
        .enumerate()
        .map(|(idx, inp)| {
            let (c, r) = ((idx as u32) % cols, (idx as u32) / cols);
            let u_min = c as f32 * cell_w + inset_u;
            let v_min = r as f32 * cell_h + inset_v;
            let u_max = ((c + 1) as f32 * cell_w - inset_u).max(u_min + 1.0e-6);
            let v_max = ((r + 1) as f32 * cell_h - inset_v).max(v_min + 1.0e-6);
            PackedChartRect {
                id: inp.id, u_min, v_min, u_max, v_max,
                px_x: (u_min * atlas_w as f32) as u32,
                px_y: (v_min * atlas_h as f32) as u32,
                px_w: ((u_max - u_min) * atlas_w as f32).max(1.0) as u32,
                px_h: ((v_max - v_min) * atlas_h as f32).max(1.0) as u32,
                rotated: false,
            }
        })
        .collect();
    let overlapping_pairs = count_overlapping_rects(&rects);
    let area: f64 = rects
        .iter()
        .map(|r| f64::from(r.u_max - r.u_min) * f64::from(r.v_max - r.v_min))
        .sum();
    PackResult {
        rects, scale_px_per_unit: 0.0,
        fill_ratio: area.clamp(0.0, 1.0) as f32,
        effective_padding_px: 0, overlapping_pairs,
    }
}

pub fn pack_charts_skyline(inputs: &[PackRectInput], opts: &PackOptions) -> PackResult {
    let (atlas_w, atlas_h) = (opts.atlas_width.max(16), opts.atlas_height.max(16));
    if inputs.is_empty() {
        return PackResult {
            rects: Vec::new(), scale_px_per_unit: 1.0, fill_ratio: 0.0,
            effective_padding_px: opts.padding_px, overlapping_pairs: 0,
        };
    }

    let mut total_area = 0.0f64;
    let mut max_dim = 1.0e-5f32;
    for inp in inputs {
        let (w, h) = (inp.metric_w.max(1.0e-5), inp.metric_h.max(1.0e-5));
        total_area += f64::from(w) * f64::from(h);
        max_dim = max_dim.max(w).max(h);
    }

    let attempts = [
        (opts.padding_px, opts.block_align.max(1)),
        (opts.padding_px.min(2), opts.block_align.clamp(1, 2)),
        (1, 1),
        (0, 1),
    ];

    for (pad, align) in attempts {
        let usable = atlas_w.saturating_sub(pad).max(atlas_h.saturating_sub(pad)).max(1) as f32;
        let area_bound =
            ((f64::from(atlas_w) * f64::from(atlas_h) * 0.96) / total_area.max(1.0e-10)).sqrt() as f32;
        let mut hi = area_bound.min(usable / max_dim).max(1.0e-4);
        let mut lo = (hi * 1.0e-3).max(1.0e-6);

        let mut best = try_pack_skyline(inputs, lo, atlas_w, atlas_h, pad, align, opts.allow_rotate);
        if best.is_none() {
            lo = 1.0e-7;
            best = try_pack_skyline(inputs, lo, atlas_w, atlas_h, pad, align, opts.allow_rotate);
        }
        let Some(mut best_cells) = best else {
            continue;
        };
        let mut best_scale = lo;

        if let Some(hi_cells) =
            try_pack_skyline(inputs, hi, atlas_w, atlas_h, pad, align, opts.allow_rotate)
        {
            best_cells = hi_cells;
            best_scale = hi;
        } else {
            for _ in 0..18 {
                let mid = 0.5 * (lo + hi);
                if let Some(mid_cells) =
                    try_pack_skyline(inputs, mid, atlas_w, atlas_h, pad, align, opts.allow_rotate)
                {
                    best_cells = mid_cells;
                    best_scale = mid;
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
        }
        return finalize_packed(best_cells, inputs.len(), atlas_w, atlas_h, pad, best_scale);
    }

    fallback_grid_pack(inputs, atlas_w, atlas_h)
}
