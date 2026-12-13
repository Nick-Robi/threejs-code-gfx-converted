const D65_WHITE: [f64; 3] = [0.95047, 1.0, 1.08883];
const CIE_EPSILON: f64 = 216.0 / 24389.0;
const CIE_KAPPA: f64 = 24389.0 / 27.0;
const POW_25_7: f64 = 6_103_515_625.0;

#[inline]
pub fn srgb_to_linear(channel: f64) -> f64 {
    let c = channel.clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
pub fn linear_to_srgb(channel: f64) -> f64 {
    let c = channel.clamp(0.0, 1.0);
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

#[inline]
pub fn srgb_u8_to_linear_rgb(rgb: [u8; 3]) -> [f64; 3] {
    [
        srgb_to_linear(f64::from(rgb[0]) / 255.0),
        srgb_to_linear(f64::from(rgb[1]) / 255.0),
        srgb_to_linear(f64::from(rgb[2]) / 255.0),
    ]
}

#[inline]
pub fn linear_rgb_to_xyz_d65(rgb: [f64; 3]) -> [f64; 3] {
    let [r, g, b] = rgb;
    [
        0.4124564 * r + 0.3575761 * g + 0.1804375 * b,
        0.2126729 * r + 0.7151522 * g + 0.0721750 * b,
        0.0193339 * r + 0.1191920 * g + 0.9503041 * b,
    ]
}

#[inline]
pub fn xyz_d65_to_linear_rgb(xyz: [f64; 3]) -> [f64; 3] {
    let [x, y, z] = xyz;
    [
        3.2404542 * x - 1.5371385 * y - 0.4985314 * z,
        -0.9692660 * x + 1.8760108 * y + 0.0415560 * z,
        0.0556434 * x - 0.2040259 * y + 1.0572252 * z,
    ]
}

#[inline]
pub fn xyz_to_ycxcz(xyz: [f64; 3]) -> [f64; 3] {
    let xn = xyz[0] / D65_WHITE[0];
    let yn = xyz[1] / D65_WHITE[1];
    let zn = xyz[2] / D65_WHITE[2];
    [
        116.0 * yn - 16.0,
        500.0 * (xn - yn),
        200.0 * (yn - zn),
    ]
}

#[inline]
pub fn ycxcz_to_xyz(ycxcz: [f64; 3]) -> [f64; 3] {
    let yn = (ycxcz[0] + 16.0) / 116.0;
    let xn = yn + ycxcz[1] / 500.0;
    let zn = yn - ycxcz[2] / 200.0;
    [xn * D65_WHITE[0], yn * D65_WHITE[1], zn * D65_WHITE[2]]
}

#[inline]
fn lab_transfer(t: f64) -> f64 {
    if t > CIE_EPSILON {
        t.cbrt()
    } else {
        (CIE_KAPPA * t + 16.0) / 116.0
    }
}

#[inline]
pub fn xyz_d65_to_lab(xyz: [f64; 3]) -> [f64; 3] {
    let fx = lab_transfer(xyz[0] / D65_WHITE[0]);
    let fy = lab_transfer(xyz[1] / D65_WHITE[1]);
    let fz = lab_transfer(xyz[2] / D65_WHITE[2]);
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

#[inline]
pub fn srgb_u8_to_lab(rgb: [u8; 3]) -> [f64; 3] {
    xyz_d65_to_lab(linear_rgb_to_xyz_d65(srgb_u8_to_linear_rgb(rgb)))
}

#[inline]
pub fn hunt_adjust(lab: [f64; 3]) -> [f64; 3] {
    let scale = 0.01 * lab[0];
    [lab[0], scale * lab[1], scale * lab[2]]
}

#[inline]
pub fn hyab_distance(lab_a: [f64; 3], lab_b: [f64; 3]) -> f64 {
    let dl = (lab_a[0] - lab_b[0]).abs();
    let da = lab_a[1] - lab_b[1];
    let db = lab_a[2] - lab_b[2];
    dl + da.hypot(db)
}

#[inline]
pub fn ciede2000(lab1: [f64; 3], lab2: [f64; 3]) -> f64 {
    let [l1, a1, b1] = lab1;
    let [l2, a2, b2] = lab2;

    let c1 = a1.hypot(b1);
    let c2 = a2.hypot(b2);
    let c_bar = 0.5 * (c1 + c2);
    let c_bar7 = c_bar.powi(7);
    let g = 0.5 * (1.0 - (c_bar7 / (c_bar7 + POW_25_7)).sqrt());

    let a1_p = (1.0 + g) * a1;
    let a2_p = (1.0 + g) * a2;
    let c1_p = a1_p.hypot(b1);
    let c2_p = a2_p.hypot(b2);

    let h1_p = hue_angle_deg(b1, a1_p);
    let h2_p = hue_angle_deg(b2, a2_p);

    let dl_p = l2 - l1;
    let dc_p = c2_p - c1_p;

    let c_prod = c1_p * c2_p;
    let dh_p = if c_prod == 0.0 {
        0.0
    } else {
        let diff = h2_p - h1_p;
        if diff.abs() <= 180.0 {
            diff
        } else if diff > 180.0 {
            diff - 360.0
        } else {
            diff + 360.0
        }
    };
    let d_cap_h_p = 2.0 * c_prod.sqrt() * (0.5 * dh_p).to_radians().sin();

    let l_bar_p = 0.5 * (l1 + l2);
    let c_bar_p = 0.5 * (c1_p + c2_p);
    let h_bar_p = if c_prod == 0.0 {
        h1_p + h2_p
    } else if (h1_p - h2_p).abs() <= 180.0 {
        0.5 * (h1_p + h2_p)
    } else if h1_p + h2_p < 360.0 {
        0.5 * (h1_p + h2_p + 360.0)
    } else {
        0.5 * (h1_p + h2_p - 360.0)
    };

    let t = 1.0 - 0.17 * (h_bar_p - 30.0).to_radians().cos()
        + 0.24 * (2.0 * h_bar_p).to_radians().cos()
        + 0.32 * (3.0 * h_bar_p + 6.0).to_radians().cos()
        - 0.20 * (4.0 * h_bar_p - 63.0).to_radians().cos();

    let d_theta = 30.0 * (-((h_bar_p - 275.0) / 25.0).powi(2)).exp();
    let c_bar_p7 = c_bar_p.powi(7);
    let r_c = 2.0 * (c_bar_p7 / (c_bar_p7 + POW_25_7)).sqrt();

    let l_delta_sq = (l_bar_p - 50.0).powi(2);
    let s_l = 1.0 + (0.015 * l_delta_sq) / (20.0 + l_delta_sq).sqrt();
    let s_c = 1.0 + 0.045 * c_bar_p;
    let s_h = 1.0 + 0.015 * c_bar_p * t;
    let r_t = -(2.0 * d_theta).to_radians().sin() * r_c;

    let tl = dl_p / s_l;
    let tc = dc_p / s_c;
    let th = d_cap_h_p / s_h;
    (tl * tl + tc * tc + th * th + r_t * tc * th).max(0.0).sqrt()
}

#[inline]
fn hue_angle_deg(b: f64, a_prime: f64) -> f64 {
    if b == 0.0 && a_prime == 0.0 {
        0.0
    } else {
        b.atan2(a_prime).to_degrees().rem_euclid(360.0)
    }
}
