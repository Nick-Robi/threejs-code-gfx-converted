use t2a_types::{T2aError, T2aResult};

pub(crate) fn tangent_span(times: &[f32], looped: bool, k: usize) -> (usize, usize, f32) {
    let last = times.len() - 1;
    if looped && (k == 0 || k == last) {
        (
            last - 1,
            1,
            (times[last] - times[last - 1]) + (times[1] - times[0]),
        )
    } else {
        let (a, b) = (k.saturating_sub(1), (k + 1).min(last));
        (a, b, times[b] - times[a])
    }
}

fn extrema(p: f64, q: f64, m: f64, n: f64) -> (f64, f64) {
    let mut lo = p.min(q);
    let mut hi = p.max(q);
    let a = 2. * (p - q) + m + n;
    let b = 3. * (q - p) - 2. * m - n;
    let d = b * b - 3. * a * m;
    if d >= 0. {
        // WHY(invariant): Catmull-Rom can overshoot either key, so `extrema` tests both stationary points using the stable quadratic formula.
        let r = -b - d.sqrt().copysign(b);
        for t in [r / (3. * a), m / r] {
            if t > 0. && t < 1. {
                let y = ((a * t + b) * t + m) * t + p;
                lo = lo.min(y);
                hi = hi.max(y);
            }
        }
    }
    (lo, hi)
}

pub(super) fn ranges(
    keys: &[Vec<f32>],
    rest: &[f32],
    times: &[f32],
    looped: bool,
) -> T2aResult<(Vec<f32>, Vec<f32>)> {
    if times.len() != keys.len()
        || times.len() < 2 + usize::from(looped)
        || times.iter().any(|t| !t.is_finite())
        || times.windows(2).any(|p| p[0] >= p[1])
    {
        return Err(T2aError::Export("invalid surface sample times".into()));
    }
    let mut minimum = vec![0_f32; rest.len()];
    let mut maximum = rest.to_vec();
    for k in 0..keys.len() - 1 {
        let (a, b, dt) = tangent_span(times, looped, k);
        let (c, d, dt1) = tangent_span(times, looped, k + 1);
        let h = f64::from(times[k + 1] - times[k]);
        let s = h / f64::from(dt);
        let t = h / f64::from(dt1);
        for j in 0..rest.len() {
            let v = |idx: usize| f64::from(keys[idx][j]);
            let (lo, hi) = extrema(v(k), v(k + 1), (v(b) - v(a)) * s, (v(d) - v(c)) * t);
            minimum[j] = minimum[j].min(lo as f32);
            maximum[j] = maximum[j].max(hi as f32);
        }
    }
    Ok((minimum, maximum))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interior_extrema_are_included_for_loop_and_open_curves() {
        assert_eq!(extrema(0., 0., 1., -1.), (0., 0.25));
        let keys: Vec<_> = [0., 1., 1., 0., 0.].into_iter().map(|x| vec![x]).collect();
        let (lo, hi) = ranges(&keys, &[0.], &[0., 1., 2., 3., 4.], true).unwrap();
        assert_eq!((lo[0], hi[0]), (-0.125, 1.125));
        let (lo, hi) = ranges(&keys, &[0.], &[0., 1., 2., 3., 4.], false).unwrap();
        assert!(lo[0] < 0. && hi[0] > 1.);
    }
}
