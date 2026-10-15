//! Orbit camera with orthographic or perspective projection to screen space.

use eframe::egui::{Pos2, Rect, pos2};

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
}

impl Default for Camera {
    fn default() -> Self {
        Self { target: [0.0; 3], yaw: (-60f64).to_radians(), pitch: 28f64.to_radians(), scale: 40.0, perspective: false }
    }
}

#[derive(Debug, Clone, Copy)]
struct Basis {
    right: [f64; 3],
    up: [f64; 3],
    toward_eye: [f64; 3],
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl Camera {
    pub fn set_view(&mut self, yaw_deg: f64, pitch_deg: f64) {
        self.yaw = yaw_deg.to_radians();
        self.pitch = pitch_deg.to_radians();
    }

    fn basis(&self) -> Basis {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let d = [cp * cy, cp * sy, sp];
        let right = [-sy, cy, 0.0];
        let f = [-d[0], -d[1], -d[2]];
        let up = [right[1] * f[2] - right[2] * f[1], right[2] * f[0] - right[0] * f[2], right[0] * f[1] - right[1] * f[0]];
        Basis { right, up, toward_eye: d }
    }

    /// Eye distance used for perspective, proportional to the visible extent.
    fn eye_distance(&self, rect: Rect) -> f64 {
        2.5 * rect.width().max(rect.height()) as f64 / self.scale
    }

    pub fn project(&self, rect: Rect, p: [f64; 3]) -> Pos2 {
        let b = self.basis();
        let rel = [p[0] - self.target[0], p[1] - self.target[1], p[2] - self.target[2]];
        let (x, y, z) = (dot(rel, b.right), dot(rel, b.up), dot(rel, b.toward_eye));
        let f = if self.perspective {
            let dist = self.eye_distance(rect);
            dist / (dist - z).max(0.05 * dist)
        } else {
            1.0
        };
        let c = rect.center();
        pos2(c.x + (x * self.scale * f) as f32, c.y - (y * self.scale * f) as f32)
    }

    /// Screen-space displacement -> world-space displacement in the view plane.
    pub fn pan(&mut self, dx: f32, dy: f32) {
        let b = self.basis();
        let (sx, sy) = (dx as f64 / self.scale, dy as f64 / self.scale);
        for k in 0..3 {
            self.target[k] -= b.right[k] * sx - b.up[k] * sy;
        }
    }

    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx as f64 * 0.008;
        self.pitch = (self.pitch + dy as f64 * 0.008).clamp(-89.9f64.to_radians(), 89.9f64.to_radians());
    }

    /// Zooms by `factor`, keeping the world point under `anchor` fixed (orthographic).
    pub fn zoom_at(&mut self, rect: Rect, anchor: Pos2, factor: f64) {
        let c = rect.center();
        let (ax, ay) = ((anchor.x - c.x) as f64, (anchor.y - c.y) as f64);
        let b = self.basis();
        let before = (ax / self.scale, -ay / self.scale);
        self.scale = (self.scale * factor).clamp(1e-3, 1e7);
        let after = (ax / self.scale, -ay / self.scale);
        for k in 0..3 {
            self.target[k] += b.right[k] * (before.0 - after.0) + b.up[k] * (before.1 - after.1);
        }
    }

    /// Frames the given points in the rectangle.
    pub fn fit(&mut self, rect: Rect, points: &[[f64; 3]]) {
        if points.is_empty() {
            return;
        }
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in points {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        self.target = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
        let b = self.basis();
        let (mut w, mut h) = (0.0f64, 0.0f64);
        for p in points {
            let rel = [p[0] - self.target[0], p[1] - self.target[1], p[2] - self.target[2]];
            w = w.max(dot(rel, b.right).abs());
            h = h.max(dot(rel, b.up).abs());
        }
        let sx = rect.width() as f64 * 0.42 / w.max(1e-6);
        let sy = rect.height() as f64 * 0.42 / h.max(1e-6);
        self.scale = sx.min(sy).clamp(1e-3, 1e7);
    }
}
