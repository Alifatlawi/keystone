//! Orbit camera with orthographic or perspective projection.
//!
//! The camera is defined by a target point, an orbit direction (yaw/pitch) and a
//! scale in pixels per metre *at the target*. Both projections share that
//! scale: in perspective the eye sits at the distance where the target plane is
//! drawn at exactly `scale` px/m, so switching modes keeps the model the same
//! size on screen. The maths is double precision (glam `DVec3`/`DMat4`); the GPU
//! gets an origin-relative single-precision matrix from [`Camera::frame`].

use eframe::egui::{Pos2, Rect, pos2};
use glam::{DMat4, DVec2, DVec3, Mat4};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub target: [f64; 3],
    /// Azimuth of the eye around global Z, radians.
    pub yaw: f64,
    /// Elevation of the eye above the XY plane, radians.
    pub pitch: f64,
    /// Pixels per metre at the target.
    pub scale: f64,
    pub perspective: bool,
    /// Vertical field of view for perspective, radians.
    pub fov_y: f64,
    /// Depth (m) kept in front of and behind the target in orthographic mode.
    pub extent: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            target: [0.0; 3],
            yaw: (-60f64).to_radians(),
            pitch: 28f64.to_radians(),
            scale: 40.0,
            perspective: false,
            fov_y: 35f64.to_radians(),
            extent: 1.0e3,
        }
    }
}

/// Orthonormal right-handed view basis: `right × up = toward_eye`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Basis {
    pub right: DVec3,
    pub up: DVec3,
    pub toward_eye: DVec3,
}

/// World-space ray; `dir` is unit length.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ray {
    pub origin: DVec3,
    pub dir: DVec3,
}

impl Ray {
    pub fn at(&self, t: f64) -> DVec3 {
        self.origin + self.dir * t
    }
}

/// Everything needed to draw one frame of one view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraFrame {
    /// World → clip (reverse-Z), double precision.
    pub view_proj: DMat4,
    /// (World − `origin`) → clip, single precision for the GPU.
    pub view_proj_rel: Mat4,
    pub rect: Rect,
    pub eye: DVec3,
    pub origin: DVec3,
}

impl CameraFrame {
    /// Screen position of a world point, `None` when it is behind the eye.
    pub fn project(&self, p: DVec3) -> Option<Pos2> {
        let clip = self.view_proj * p.extend(1.0);
        if clip.w <= 0.0 {
            return None;
        }
        let s = clip_to_screen(self.rect, clip.truncate() / clip.w);
        Some(pos2(s.x as f32, s.y as f32))
    }
}

/// NDC (x, y in −1..1, y up) → screen pixels (y down).
fn clip_to_screen(rect: Rect, ndc: DVec3) -> DVec2 {
    let c = rect.center();
    DVec2::new(c.x as f64 + ndc.x * rect.width() as f64 / 2.0, c.y as f64 - ndc.y * rect.height() as f64 / 2.0)
}

fn v3(p: [f64; 3]) -> DVec3 {
    DVec3::from_array(p)
}

impl Camera {
    pub fn set_view(&mut self, yaw_deg: f64, pitch_deg: f64) {
        self.yaw = yaw_deg.to_radians();
        self.pitch = pitch_deg.to_radians();
    }

    pub fn basis(&self) -> Basis {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let toward_eye = DVec3::new(cp * cy, cp * sy, sp);
        let right = DVec3::new(-sy, cy, 0.0);
        let up = right.cross(-toward_eye);
        Basis { right, up, toward_eye }
    }

    fn target_v(&self) -> DVec3 {
        v3(self.target)
    }

    /// Focal length in pixels for perspective.
    fn focal_px(&self, rect: Rect) -> f64 {
        (rect.height().max(1.0) as f64 / 2.0) / (self.fov_y / 2.0).tan()
    }

    /// Distance from the eye to the target. In perspective this keeps the target
    /// plane at `scale` px/m; in orthographic the eye is pulled back by `extent`.
    pub fn eye_distance(&self, rect: Rect) -> f64 {
        if self.perspective { self.focal_px(rect) / self.scale } else { self.extent }
    }

    pub fn eye(&self, rect: Rect) -> DVec3 {
        self.target_v() + self.basis().toward_eye * self.eye_distance(rect)
    }

    /// World → view transform for coordinates measured from `origin`.
    pub fn view(&self, rect: Rect, origin: DVec3) -> DMat4 {
        let b = self.basis();
        DMat4::look_at_rh(self.eye(rect) - origin, self.target_v() - origin, b.up)
    }

    /// View → clip projection with reverse Z (near → 1, far → 0).
    pub fn proj(&self, rect: Rect) -> DMat4 {
        let (w, h) = (rect.width().max(1.0) as f64, rect.height().max(1.0) as f64);
        if self.perspective {
            let near = (self.eye_distance(rect) * 1e-3).max(1e-6);
            DMat4::perspective_infinite_reverse_rh(self.fov_y, w / h, near)
        } else {
            let (hw, hh) = (w / 2.0 / self.scale, h / 2.0 / self.scale);
            // Near and far swapped so that depth runs 1 (near) → 0 (far).
            DMat4::orthographic_rh(-hw, hw, -hh, hh, 2.0 * self.extent, 0.0)
        }
    }

    pub fn frame(&self, rect: Rect, origin: DVec3) -> CameraFrame {
        let proj = self.proj(rect);
        CameraFrame {
            view_proj: proj * self.view(rect, DVec3::ZERO),
            view_proj_rel: (proj * self.view(rect, origin)).as_mat4(),
            rect,
            eye: self.eye(rect),
            origin,
        }
    }

    /// Pixel offset from the rectangle centre (x right, y up) and distance in
    /// front of the eye (m). Points behind the eye are clamped in perspective.
    fn screen_offset(&self, rect: Rect, p: DVec3) -> (f64, f64, f64) {
        let b = self.basis();
        let rel = p - self.target_v();
        let (x, y, z) = (rel.dot(b.right), rel.dot(b.up), rel.dot(b.toward_eye));
        if self.perspective {
            let d = self.eye_distance(rect);
            let depth = d - z;
            let f = self.focal_px(rect) / depth.max(0.05 * d);
            (x * f, y * f, depth)
        } else {
            (x * self.scale, y * self.scale, self.extent - z)
        }
    }

    /// Screen position in double precision and distance in front of the eye (m).
    pub fn project_d(&self, rect: Rect, p: DVec3) -> (DVec2, f64) {
        let (x, y, depth) = self.screen_offset(rect, p);
        let c = rect.center();
        (DVec2::new(c.x as f64 + x, c.y as f64 - y), depth)
    }

    pub fn project(&self, rect: Rect, p: [f64; 3]) -> Pos2 {
        let (x, y, _) = self.screen_offset(rect, v3(p));
        let c = rect.center();
        pos2(c.x + x as f32, c.y - y as f32)
    }

    /// Like [`Camera::project`] but `None` for points at or behind the eye
    /// (perspective only; orthographic always projects).
    pub fn project_checked(&self, rect: Rect, p: [f64; 3]) -> Option<Pos2> {
        let (x, y, depth) = self.screen_offset(rect, v3(p));
        if self.perspective && depth <= self.eye_distance(rect) * 1e-6 {
            return None;
        }
        let c = rect.center();
        Some(pos2(c.x + x as f32, c.y - y as f32))
    }

    /// Ray through a screen position given in double precision.
    pub fn ray_d(&self, rect: Rect, pos: DVec2) -> Ray {
        let b = self.basis();
        let c = rect.center();
        let (px, py) = (pos.x - c.x as f64, -(pos.y - c.y as f64));
        if self.perspective {
            let f = self.focal_px(rect);
            let dir = (b.right * (px / f) + b.up * (py / f) - b.toward_eye).normalize();
            Ray { origin: self.eye(rect), dir }
        } else {
            let origin = self.target_v() + b.right * (px / self.scale) + b.up * (py / self.scale) + b.toward_eye * self.extent;
            Ray { origin, dir: -b.toward_eye }
        }
    }

    /// World-space ray through a screen position (for picking).
    pub fn ray(&self, rect: Rect, pos: Pos2) -> Ray {
        self.ray_d(rect, DVec2::new(pos.x as f64, pos.y as f64))
    }

    /// Screen-space displacement -> world-space displacement in the view plane.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        let b = self.basis();
        let (sx, sy) = (dx as f64 / self.scale, dy as f64 / self.scale);
        let t = self.target_v() - (b.right * sx - b.up * sy);
        self.target = t.to_array();
    }

    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx as f64 * 0.008;
        self.pitch = (self.pitch + dy as f64 * 0.008).clamp(-89.9f64.to_radians(), 89.9f64.to_radians());
    }

    /// Zooms by `factor`, keeping the point of the target plane under `anchor`
    /// fixed on screen (exact in both projections, since the target plane is
    /// always drawn at `scale` px/m).
    pub fn zoom_at(&mut self, rect: Rect, anchor: Pos2, factor: f64) {
        let c = rect.center();
        let (ax, ay) = (anchor.x as f64 - c.x as f64, anchor.y as f64 - c.y as f64);
        let b = self.basis();
        let before = (ax / self.scale, -ay / self.scale);
        self.scale = (self.scale * factor).clamp(1e-3, 1e7);
        let after = (ax / self.scale, -ay / self.scale);
        let t = self.target_v() + b.right * (before.0 - after.0) + b.up * (before.1 - after.1);
        self.target = t.to_array();
    }

    /// Distance of `p` in front of the eye along the view direction (m).
    pub fn depth(&self, rect: Rect, p: [f64; 3]) -> f64 {
        self.eye_distance(rect) - (v3(p) - self.target_v()).dot(self.basis().toward_eye)
    }

    /// Nearest depth at which overlays are drawn (perspective near plane).
    pub fn near_depth(&self, rect: Rect) -> f64 {
        if self.perspective { (self.eye_distance(rect) * 1e-3).max(1e-6) } else { f64::NEG_INFINITY }
    }

    /// Screen segment of the world segment `a`-`b`, clipped at the near plane;
    /// `None` when it lies entirely behind the eye.
    pub fn project_segment(&self, rect: Rect, a: [f64; 3], b: [f64; 3]) -> Option<(Pos2, Pos2)> {
        let near = self.near_depth(rect);
        let (da, db) = (self.depth(rect, a), self.depth(rect, b));
        if da < near && db < near {
            return None;
        }
        let cut = |p: [f64; 3], dp: f64, q: [f64; 3], dq: f64| -> [f64; 3] {
            if dp >= near {
                return p;
            }
            let t = (near - dp) / (dq - dp);
            (v3(p) + (v3(q) - v3(p)) * t).to_array()
        };
        let (a2, b2) = (cut(a, da, b, db), cut(b, db, a, da));
        Some((self.project(rect, a2), self.project(rect, b2)))
    }

    /// Fly-through: moves eye and target together by `right`, `forward` (along
    /// the view direction) and `up` (global Z) metres.
    pub fn fly_move(&mut self, right: f64, forward: f64, up: f64) {
        let b = self.basis();
        let t = self.target_v() + b.right * right - b.toward_eye * forward + DVec3::Z * up;
        self.target = t.to_array();
    }

    /// Fly-through: turns the view about the eye (the eye stays in place).
    pub fn fly_look(&mut self, rect: Rect, dx: f32, dy: f32) {
        let eye = self.eye(rect);
        self.yaw -= dx as f64 * 0.004;
        self.pitch = (self.pitch + dy as f64 * 0.004).clamp(-89.0f64.to_radians(), 89.0f64.to_radians());
        let t = eye - self.basis().toward_eye * self.eye_distance(rect);
        self.target = t.to_array();
    }

    /// Frames the given points in the rectangle.
    pub fn fit(&mut self, rect: Rect, points: &[[f64; 3]]) {
        if points.is_empty() {
            return;
        }
        let mut lo = DVec3::INFINITY;
        let mut hi = DVec3::NEG_INFINITY;
        for &p in points {
            lo = lo.min(v3(p));
            hi = hi.max(v3(p));
        }
        let target = (lo + hi) / 2.0;
        self.target = target.to_array();
        let b = self.basis();
        let (mut w, mut h) = (0.0f64, 0.0f64);
        for &p in points {
            let rel = v3(p) - target;
            w = w.max(rel.dot(b.right).abs());
            h = h.max(rel.dot(b.up).abs());
        }
        let sx = rect.width() as f64 * 0.42 / w.max(1e-6);
        let sy = rect.height() as f64 * 0.42 / h.max(1e-6);
        self.scale = sx.min(sy).clamp(1e-3, 1e7);
        self.extent = self.extent.max(4.0 * (hi - lo).length());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::vec2;

    /// The projection as implemented before the camera moved onto matrices.
    mod reference {
        use eframe::egui::{Pos2, Rect, pos2};

        fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
            a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
        }

        pub fn project_ortho(target: [f64; 3], yaw: f64, pitch: f64, scale: f64, rect: Rect, p: [f64; 3]) -> Pos2 {
            let (sy, cy) = yaw.sin_cos();
            let (sp, cp) = pitch.sin_cos();
            let d = [cp * cy, cp * sy, sp];
            let right = [-sy, cy, 0.0];
            let f = [-d[0], -d[1], -d[2]];
            let up = [right[1] * f[2] - right[2] * f[1], right[2] * f[0] - right[0] * f[2], right[0] * f[1] - right[1] * f[0]];
            let rel = [p[0] - target[0], p[1] - target[1], p[2] - target[2]];
            let (x, y) = (dot(rel, right), dot(rel, up));
            let c = rect.center();
            pos2(c.x + (x * scale) as f32, c.y - (y * scale) as f32)
        }
    }

    /// Small deterministic generator (no extra dependency).
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> f64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }
        fn range(&mut self, lo: f64, hi: f64) -> f64 {
            lo + (hi - lo) * self.next()
        }
        fn point(&mut self, r: f64) -> [f64; 3] {
            [self.range(-r, r), self.range(-r, r), self.range(-r, r)]
        }
    }

    fn rect() -> Rect {
        Rect::from_min_size(pos2(13.0, 47.0), vec2(1000.0, 640.0))
    }

    fn random_camera(g: &mut Lcg, perspective: bool) -> Camera {
        Camera {
            target: g.point(20.0),
            yaw: g.range(-3.2, 3.2),
            pitch: g.range(-1.5, 1.5),
            scale: g.range(5.0, 200.0),
            perspective,
            ..Camera::default()
        }
    }

    #[test]
    fn orthographic_matches_previous_formula() {
        let mut g = Lcg(7);
        for _ in 0..200 {
            let cam = random_camera(&mut g, false);
            for _ in 0..20 {
                let p = g.point(50.0);
                let a = cam.project(rect(), p);
                let b = reference::project_ortho(cam.target, cam.yaw, cam.pitch, cam.scale, rect(), p);
                assert!((a - b).length() <= 1e-6, "{a:?} vs {b:?}");
            }
        }
    }

    #[test]
    fn project_matches_view_projection_matrix() {
        let mut g = Lcg(11);
        for perspective in [false, true] {
            for _ in 0..100 {
                let cam = random_camera(&mut g, perspective);
                let frame = cam.frame(rect(), DVec3::new(3.0, -2.0, 1.0));
                for _ in 0..20 {
                    // Keep points well in front of the eye.
                    let p = v3(cam.target) + DVec3::from_array(g.point(1.0)) * (100.0 / cam.scale);
                    let (s, depth) = cam.project_d(rect(), p);
                    assert!(depth > 0.0);
                    let clip = frame.view_proj * p.extend(1.0);
                    let m = clip_to_screen(rect(), clip.truncate() / clip.w);
                    assert!((s - m).length() <= 1e-6 * (1.0 + s.length()), "{perspective}: {s:?} vs {m:?}");
                    let ndc_z = clip.z / clip.w;
                    assert!((0.0..=1.0).contains(&ndc_z), "depth {ndc_z} outside the clip range");
                    // The single-precision origin-relative matrix agrees to f32 accuracy.
                    let rel = (p - frame.origin).as_vec3();
                    let c32 = frame.view_proj_rel * rel.extend(1.0);
                    let m32 = clip_to_screen(rect(), (c32.truncate() / c32.w).as_dvec3());
                    assert!((s - m32).length() <= 1e-2, "{perspective}: f32 path {s:?} vs {m32:?}");
                    assert!((frame.project(p).unwrap() - pos2(s.x as f32, s.y as f32)).length() < 1e-3);
                }
            }
        }
    }

    #[test]
    fn reverse_z_puts_nearer_points_at_larger_depth() {
        for perspective in [false, true] {
            let cam = Camera { perspective, ..Camera::default() };
            let frame = cam.frame(rect(), DVec3::ZERO);
            let toward = cam.basis().toward_eye;
            let depth = |p: DVec3| {
                let c = frame.view_proj * p.extend(1.0);
                c.z / c.w
            };
            assert!(depth(toward * 0.5) > depth(DVec3::ZERO));
            assert!(depth(DVec3::ZERO) > depth(-toward * 0.5));
        }
    }

    #[test]
    fn ray_passes_through_projected_point() {
        let mut g = Lcg(23);
        for perspective in [false, true] {
            for _ in 0..100 {
                let cam = random_camera(&mut g, perspective);
                for _ in 0..10 {
                    let p = v3(cam.target) + DVec3::from_array(g.point(1.0)) * (100.0 / cam.scale);
                    let (s, _) = cam.project_d(rect(), p);
                    let ray = cam.ray_d(rect(), s);
                    assert!((ray.dir.length() - 1.0).abs() < 1e-12);
                    let t = (p - ray.origin).dot(ray.dir);
                    assert!(t > 0.0, "point behind the ray origin");
                    let miss = (ray.at(t) - p).length();
                    assert!(miss <= 1e-9, "{perspective}: ray misses by {miss}");
                    // Through the single-precision screen position: within a fraction of a pixel.
                    let ray32 = cam.ray(rect(), cam.project(rect(), p.to_array()));
                    let t32 = (p - ray32.origin).dot(ray32.dir);
                    assert!((ray32.at(t32) - p).length() * cam.scale <= 1e-2);
                }
            }
        }
    }

    #[test]
    fn zoom_keeps_anchor_fixed() {
        let mut g = Lcg(5);
        for perspective in [false, true] {
            for _ in 0..50 {
                let mut cam = random_camera(&mut g, perspective);
                let anchor = pos2(g.range(13.0, 1013.0) as f32, g.range(47.0, 687.0) as f32);
                // World point under the anchor on the target plane.
                let point_under = |cam: &Camera| {
                    let ray = cam.ray(rect(), anchor);
                    let n = cam.basis().toward_eye;
                    let t = (v3(cam.target) - ray.origin).dot(n) / ray.dir.dot(n);
                    ray.at(t)
                };
                let before = point_under(&cam);
                cam.zoom_at(rect(), anchor, g.range(0.5, 2.0));
                let after = point_under(&cam);
                assert!((before - after).length() <= 1e-9 * (1.0 + before.length()), "{before} vs {after}");
                assert!((cam.project(rect(), before.to_array()) - anchor).length() < 1e-3);
            }
        }
    }

    #[test]
    fn perspective_keeps_target_scale() {
        let mut g = Lcg(3);
        for _ in 0..50 {
            let cam = random_camera(&mut g, true);
            let r = rect();
            let c = cam.project(r, cam.target);
            assert!((c - r.center()).length() < 1e-3);
            let right = cam.basis().right;
            for sign in [-1.0, 1.0] {
                let p = v3(cam.target) + right * sign;
                let s = cam.project(r, p.to_array());
                assert!(((s.x - c.x) as f64 - sign * cam.scale).abs() < 1e-3 * cam.scale.max(1.0));
                assert!((s.y - c.y).abs() < 1e-3);
            }
        }
    }

    #[test]
    fn project_checked_rejects_points_behind_the_eye() {
        let cam = Camera { perspective: true, ..Camera::default() };
        let r = rect();
        let eye = cam.eye(r);
        let toward = cam.basis().toward_eye;
        assert!(cam.project_checked(r, (eye + toward).to_array()).is_none());
        assert!(cam.project_checked(r, (eye - toward).to_array()).is_some());
        let ortho = Camera::default();
        assert!(ortho.project_checked(r, (eye + toward).to_array()).is_some());
    }

    #[test]
    fn segments_are_clipped_at_the_near_plane() {
        let cam = Camera { perspective: true, ..Camera::default() };
        let r = rect();
        let eye = cam.eye(r);
        let toward = cam.basis().toward_eye;
        let behind = (eye + toward * 2.0).to_array();
        let front = (eye - toward * 5.0 + cam.basis().right * 0.5).to_array();
        let (a, b) = cam.project_segment(r, behind, front).expect("partly visible");
        assert!((b - cam.project(r, front)).length() < 1e-3);
        assert!(a.x.is_finite() && a.y.is_finite());
        assert!(cam.project_segment(r, behind, (eye + toward).to_array()).is_none());
    }

    #[test]
    fn fly_look_keeps_the_eye_in_place() {
        let mut cam = Camera { perspective: true, ..Camera::default() };
        let r = rect();
        let eye = cam.eye(r);
        cam.fly_look(r, 40.0, -25.0);
        assert!((cam.eye(r) - eye).length() < 1e-9);
        cam.fly_move(1.0, 2.0, 3.0);
        assert!((cam.eye(r) - eye).length() > 1.0);
    }

    #[test]
    fn fit_frames_points() {
        let mut cam = Camera::default();
        let pts = [[0.0, 0.0, 0.0], [10.0, 6.0, 4.0]];
        cam.fit(rect(), &pts);
        for p in pts {
            assert!(rect().contains(cam.project(rect(), p)));
        }
        assert_eq!(cam.target, [5.0, 3.0, 2.0]);
    }
}
