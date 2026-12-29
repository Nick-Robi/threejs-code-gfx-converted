use glam::{Mat4, Vec3, Vec4};
use t2a_types::Box3Bounds;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbitCamera {
    pub target: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub fov_y_rad: f32,
    pub orthographic: bool,
    pub ortho_half_height: f32,
    pub near: f32,
    pub far: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            target: [0.0, 0.5, 0.0],
            yaw: 0.65,
            pitch: 0.35,
            distance: 3.0,
            fov_y_rad: 45.0_f32.to_radians(),
            orthographic: false,
            ortho_half_height: 0.0,
            near: 0.02,
            far: 200.0,
        }
    }
}

impl OrbitCamera {
    pub fn fit_bounds(bounds: &Box3Bounds) -> Self {
        let mut cam = Self::default();
        cam.fit_to_bounds(bounds);
        cam
    }

    pub fn fit_to_bounds(&mut self, bounds: &Box3Bounds) {
        if !bounds.is_finite() {
            return;
        }
        let center = bounds.center();
        let size = Vec3::from(bounds.size());
        let radius = (size.length() * 0.5).max(0.1);
        let half_fov = (self.fov_y_rad * 0.5).clamp(0.1, 1.4);
        let distance = (radius / half_fov.sin()) * 1.35;

        self.target = center;
        self.distance = distance.clamp(0.15, 5000.0);
        self.near = (self.distance * 0.005).clamp(0.002, 1.0);
        self.far = (self.distance * 50.0).max(self.near + 100.0);
    }

    pub fn orbit(&mut self, delta_yaw: f32, delta_pitch: f32) {
        if delta_yaw.is_finite() {
            self.yaw += delta_yaw;
        }
        if delta_pitch.is_finite() {
            self.pitch = (self.pitch + delta_pitch).clamp(-1.54, 1.54);
        }
    }

    pub fn pan(&mut self, delta_right: f32, delta_up: f32) {
        if !(delta_right.is_finite() && delta_up.is_finite()) {
            return;
        }
        let eye = self.eye_position();
        let target = Vec3::from(self.target);
        let forward = (target - eye).normalize_or_zero();
        let right = forward.cross(Vec3::Y).normalize_or_zero();
        let up = right.cross(forward).normalize_or_zero();
        let scale = self.distance.max(0.1);
        let next = target + right * (delta_right * scale) + up * (delta_up * scale);
        self.target = next.to_array();
    }

    pub fn zoom(&mut self, factor: f32) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        if self.orthographic && self.ortho_half_height > 0.0 {
            self.ortho_half_height = (self.ortho_half_height * factor).clamp(1e-5, 5000.0);
            return;
        }
        self.distance = (self.distance * factor).clamp(0.05, 5000.0);
        self.near = (self.distance * 0.005).clamp(0.002, 1.0);
        self.far = (self.distance * 50.0).max(self.near + 100.0);
    }

    pub fn eye_position(&self) -> Vec3 {
        let cos_p = self.pitch.cos();
        let offset = Vec3::new(
            self.distance * cos_p * self.yaw.sin(),
            self.distance * self.pitch.sin(),
            self.distance * cos_p * self.yaw.cos(),
        );
        Vec3::from(self.target) + offset
    }

    pub fn view_matrix(&self) -> Mat4 {
        let eye = self.eye_position();
        let center = Vec3::from(self.target);
        let f = (center - eye).normalize_or_zero();
        let f = if f.length_squared() < 0.25 { Vec3::NEG_Z } else { f };
        let s = f.cross(Vec3::Y).normalize_or_zero();
        let s = if s.length_squared() < 0.25 { Vec3::X } else { s };
        let u = s.cross(f);
        Mat4::from_cols(
            Vec4::new(s.x, u.x, -f.x, 0.0),
            Vec4::new(s.y, u.y, -f.y, 0.0),
            Vec4::new(s.z, u.z, -f.z, 0.0),
            Vec4::new(-s.dot(eye), -u.dot(eye), f.dot(eye), 1.0),
        )
    }

    pub fn projection_matrix(&self, aspect: f32) -> Mat4 {
        let aspect = aspect.max(1e-4);
        if self.orthographic {
            let half_h = if self.ortho_half_height > 0.0 {
                self.ortho_half_height
            } else {
                (self.distance * (0.5 * self.fov_y_rad).tan()).max(1e-5)
            };
            let half_w = half_h * aspect;
            let depth = 1. / (self.near - self.far);
            Mat4::from_cols(
                Vec4::X / half_w, Vec4::Y / half_h, Vec4::Z * depth,
                Vec4::new(0., 0., self.near * depth, 1.),
            )
        } else {
            let h = 1. / (0.5 * self.fov_y_rad).tan();
            let r = self.far / (self.near - self.far);
            Mat4::from_cols(
                Vec4::X * (h / aspect), Vec4::Y * h,
                Vec4::new(0., 0., r, -1.), Vec4::Z * (r * self.near),
            )
        }
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.projection_matrix(aspect) * self.view_matrix()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orthographic_pixel_scale_is_isotropic_and_depth_independent() {
        let mut cam = OrbitCamera {
            orthographic: true, ortho_half_height: 2., near: 0.1, far: 100.,
            pitch: 0., yaw: 0., target: [0.; 3], ..Default::default()
        };
        for height in [2., 0.] {
            cam.ortho_half_height = height;
            let matrix = cam.view_proj(2.);
            let width = |z| {
                let p = |v| matrix.project_point3(Vec3::new(0., 0., z) + v);
                let delta = p(Vec3::X + Vec3::Y) - p(Vec3::ZERO);
                assert!((delta.x * 400. - delta.y * 200.).abs() < 1e-5);
                delta.x * 400.
            };
            assert!((width(0.) - width(-50.)).abs() < 1e-5);
            if height > 0. { assert!((width(0.) - 100.).abs() < 1e-5); }
            let projection = cam.projection_matrix(2.);
            let depth = |d| projection.project_point3(Vec3::NEG_Z * d).z;
            assert!(depth(cam.near).abs() < 1e-6 && (depth(cam.far) - 1.).abs() < 1e-6);
        }
    }
}
