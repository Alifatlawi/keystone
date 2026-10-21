//! Small previews of the recent models for Home: the frames and area edges
//! seen from the front right and above (the default 3D view), as a list of
//! 2D segments in a 0…1000 box. No GPU is needed; a preview is made when a
//! model is saved or opened, or later in the background for files opened
//! before ([`Loader`]), and kept with the file's modification time so a
//! changed file gets a new one.

use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use keystone_core::Model;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

/// Most segments kept per preview (larger models are thinned evenly).
const MAX_SEGMENTS: usize = 1500;
/// The coordinate range of the box.
const RANGE: f32 = 1000.0;

/// The 2D line drawing of a model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Preview {
    /// Width over height of the drawing.
    pub aspect: f32,
    /// x0, y0, x1, y1 of each segment; the longer side of the drawing spans
    /// 0…1000, y downwards.
    pub segments: Vec<u16>,
}

impl Preview {
    /// The preview of `m`: frames and area edges, or the grid's base level
    /// for a model without objects.
    pub fn of(m: &Model) -> Self {
        let mut lines: Vec<([f64; 3], [f64; 3])> = Vec::new();
        let pos = |j: keystone_core::JointId| m.joints.get(j).map(|x| x.position);
        for f in m.frames.values() {
            if let (Some(a), Some(b)) = (pos(f.joint_i), pos(f.joint_j)) {
                lines.push((a, b));
            }
        }
        for a in m.areas.values() {
            let pts: Vec<[f64; 3]> = a.joints.iter().filter_map(|&j| pos(j)).collect();
            for k in 0..pts.len() {
                if pts.len() > 1 {
                    lines.push((pts[k], pts[(k + 1) % pts.len()]));
                }
            }
        }
        if lines.is_empty() {
            let g = &m.grid;
            let z = g.z.iter().copied().fold(f64::INFINITY, f64::min);
            let z = if z.is_finite() { z } else { 0.0 };
            let span = |v: &[f64]| (v.iter().copied().fold(f64::INFINITY, f64::min), v.iter().copied().fold(f64::NEG_INFINITY, f64::max));
            let ((x0, x1), (y0, y1)) = (span(&g.x), span(&g.y));
            if x0.is_finite() && y0.is_finite() {
                lines.extend(g.x.iter().map(|&x| ([x, y0, z], [x, y1, z])));
                lines.extend(g.y.iter().map(|&y| ([x0, y, z], [x1, y, z])));
            }
        }
        if lines.len() > MAX_SEGMENTS {
            let step = lines.len().div_ceil(MAX_SEGMENTS);
            lines = lines.into_iter().step_by(step).collect();
        }
        Self::project(&lines)
    }

    fn project(lines: &[([f64; 3], [f64; 3])]) -> Self {
        // Looking from the front right (+X, −Y) and 25° above.
        let (az, el) = ((-50f64).to_radians(), 25f64.to_radians());
        let right = [-az.sin(), az.cos(), 0.0];
        let up = [-az.cos() * el.sin(), -az.sin() * el.sin(), el.cos()];
        let dot = |p: [f64; 3], v: [f64; 3]| p[0] * v[0] + p[1] * v[1] + p[2] * v[2];
        let flat: Vec<[f64; 4]> = lines.iter().map(|&(a, b)| [dot(a, right), -dot(a, up), dot(b, right), -dot(b, up)]).collect();
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for s in &flat {
            for k in 0..2 {
                lo[k] = lo[k].min(s[k]).min(s[k + 2]);
                hi[k] = hi[k].max(s[k]).max(s[k + 2]);
            }
        }
        let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
        let size = w.max(h);
        if flat.is_empty() || !(size > 1e-9) {
            return Self::default();
        }
        let scale = RANGE as f64 / size;
        let q = |v: f64, k: usize| ((v - lo[k]) * scale).round().clamp(0.0, RANGE as f64) as u16;
        let segments = flat.iter().flat_map(|s| [q(s[0], 0), q(s[1], 1), q(s[2], 0), q(s[3], 1)]).collect();
        Self { aspect: ((w / h.max(size * 0.02)) as f32).clamp(0.05, 50.0), segments }
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    /// Draws the preview centred in `rect`, `margin` points inside it.
    pub fn paint(&self, painter: &egui::Painter, rect: Rect, margin: f32, color: Color32) {
        let inner = rect.shrink(margin);
        if self.is_empty() || inner.width() <= 1.0 || inner.height() <= 1.0 {
            return;
        }
        // The drawing's own box (longer side = RANGE), fitted into `inner`.
        let (bw, bh) = if self.aspect >= 1.0 { (RANGE, RANGE / self.aspect) } else { (RANGE * self.aspect, RANGE) };
        let scale = (inner.width() / bw).min(inner.height() / bh);
        let origin = inner.center() - egui::vec2(bw, bh) * scale / 2.0;
        let at = |x: u16, y: u16| Pos2::new(origin.x + x as f32 * scale, origin.y + y as f32 * scale);
        let stroke = Stroke::new(1.0, color);
        for s in self.segments.chunks_exact(4) {
            painter.line_segment([at(s[0], s[1]), at(s[2], s[3])], stroke);
        }
    }
}

/// Previews by file, each with the modification time it was made for.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct PreviewCache(BTreeMap<String, (u64, Preview)>);

impl PreviewCache {
    pub fn insert(&mut self, key: String, modified: u64, preview: Preview) {
        self.0.insert(key, (modified, preview));
    }

    /// The preview of `key` when it was made for the file modified at `modified`.
    pub fn get(&self, key: &str, modified: u64) -> Option<&Preview> {
        self.0.get(key).filter(|(t, _)| *t == modified).map(|(_, p)| p)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&str) -> bool) {
        self.0.retain(|k, _| keep(k));
    }
}

/// The modification time of a file (seconds since 1970).
pub fn modified(path: &Path) -> Option<u64> {
    let t = std::fs::metadata(path).ok()?.modified().ok()?;
    t.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs())
}

/// Makes previews of files in a background thread, one at a time.
#[derive(Default)]
pub struct Loader {
    jobs: Option<mpsc::Sender<(PathBuf, u64, egui::Context)>>,
    done: Option<mpsc::Receiver<(PathBuf, u64, Preview)>>,
    /// Files asked for and not back yet (each asked once per run).
    asked: Vec<PathBuf>,
    waiting: usize,
}

impl Loader {
    /// Asks for the preview of `path` as modified at `modified` (once per run).
    pub fn request(&mut self, path: &Path, modified: u64, ctx: &egui::Context) {
        if self.asked.iter().any(|p| p == path) {
            return;
        }
        self.asked.push(path.to_path_buf());
        if self.jobs.is_none() {
            let (jobs, rx) = mpsc::channel::<(PathBuf, u64, egui::Context)>();
            let (tx, done) = mpsc::channel();
            let spawned = std::thread::Builder::new().name("keystone-previews".into()).spawn(move || {
                for (path, modified, ctx) in rx {
                    // An unreadable file gets an empty preview (the placeholder).
                    let preview = keystone_io::load_document(&path).map(|d| Preview::of(&d.model)).unwrap_or_default();
                    if tx.send((path, modified, preview)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
            if spawned.is_err() {
                return;
            }
            self.jobs = Some(jobs);
            self.done = Some(done);
        }
        if let Some(j) = &self.jobs {
            if j.send((path.to_path_buf(), modified, ctx.clone())).is_ok() {
                self.waiting += 1;
            }
        }
    }

    /// Previews made since the last call.
    pub fn take_done(&mut self) -> Vec<(PathBuf, u64, Preview)> {
        let out: Vec<_> = self.done.as_ref().map(|d| d.try_iter().collect()).unwrap_or_default();
        self.waiting -= out.len().min(self.waiting);
        out
    }

    /// Previews asked for and not made yet.
    pub fn pending(&self) -> usize {
        self.waiting
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::templates;

    #[test]
    fn a_frame_gives_one_segment_per_member() {
        let m = templates::portal_frame_2d(2, 6.0, 2, 3.5);
        let p = Preview::of(&m);
        assert_eq!(p.segments.len(), 4 * m.frames.len());
        assert!(p.segments.iter().all(|&v| v <= 1000));
        assert!(p.segments.contains(&0) && p.segments.contains(&1000), "the drawing fills its box");
        assert!(p.aspect > 0.05);
    }

    #[test]
    fn an_empty_model_shows_its_grid_and_large_models_are_thinned() {
        let mut m = templates::blank_on(&[0.0, 6.0, 12.0], &[0.0, 5.0], &[0.0, 3.5]);
        m.frames = Default::default();
        let p = Preview::of(&m);
        assert_eq!(p.segments.len(), 4 * (3 + 2), "grid lines at the base level");
        assert!(Preview::of(&Model::new("empty")).is_empty());
        let big = templates::space_frame_on(&(0..30).map(|k| k as f64 * 5.0).collect::<Vec<_>>(), &(0..10).map(|k| k as f64 * 5.0).collect::<Vec<_>>(), &(0..8).map(|k| k as f64 * 3.0).collect::<Vec<_>>());
        assert!(big.frames.len() > MAX_SEGMENTS);
        assert!(Preview::of(&big).segments.len() / 4 <= MAX_SEGMENTS);
    }

    #[test]
    fn the_cache_follows_the_file_time() {
        let mut c = PreviewCache::default();
        c.insert("a".into(), 5, Preview::of(&templates::portal_frame_2d(1, 6.0, 1, 3.0)));
        assert!(c.get("a", 5).is_some());
        assert!(c.get("a", 6).is_none());
        c.retain(|k| k != "a");
        assert!(c.get("a", 5).is_none());
    }
}
