//! Writing the distributed loads into the model, and finding out whether the
//! loads in the model are still what the load areas give (stale check).
//!
//! Every generated load carries [`GeneratedBy::LoadArea`]; [`apply`] removes
//! exactly those and appends the new ones in a fixed order (load areas by
//! id, then loads, frames, pieces), so running it twice on an unchanged
//! model changes nothing and [`is_stale`] can compare the lists directly.

use super::distribute::{AreaDistribution, distribute, loads};
use keystone_core::{Distribution, FrameLoad, FrameLoadKind, GeneratedBy, JointLoad, LoadAreaId, LoadDirection, Model, PatternId};
use std::collections::BTreeMap;

/// The force of one pattern on a load area: what the pressure gives over the
/// area, and what the generated loads add up to (both as resultant
/// magnitudes, N).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PatternTotal {
    pub pattern: PatternId,
    pub applied: f64,
    pub distributed: f64,
}

/// What happened to one load area.
#[derive(Debug, Clone, PartialEq)]
pub struct AreaReport {
    pub id: LoadAreaId,
    pub name: String,
    /// True area, m² (0 when it could not be distributed).
    pub area: f64,
    /// The method used.
    pub method: Distribution,
    /// Why the area could not be distributed (it then generates nothing).
    pub error: Option<String>,
    pub warnings: Vec<String>,
    /// Number of frames and joints that receive load.
    pub frames: usize,
    pub joints: usize,
    pub totals: Vec<PatternTotal>,
}

/// The loads of every load area of a model.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Generation {
    pub frame_loads: Vec<FrameLoad>,
    pub joint_loads: Vec<JointLoad>,
    pub reports: Vec<AreaReport>,
    pub distributions: BTreeMap<LoadAreaId, AreaDistribution>,
}

impl Generation {
    pub fn report(&self, id: LoadAreaId) -> Option<&AreaReport> {
        self.reports.iter().find(|r| r.id == id)
    }

    /// Every warning and error, prefixed with the load area's name, with
    /// what to do (roadmap U2).
    pub fn messages(&self) -> Vec<keystone_core::Message> {
        use keystone_core::{Message, Topic};
        let mut out = Vec::new();
        for r in &self.reports {
            if let Some(e) = &r.error {
                out.push(
                    Message::error(format!("Load area {} was not distributed to the frames: {e}", r.name))
                        .help("Its loads are not applied. Redraw the load area on corners that enclose one plane floor panel, or remove it.")
                        .open(Topic::FloorLoads),
                );
            }
            out.extend(r.warnings.iter().map(|w| Message::warning(format!("Load area {}: {w}", r.name)).open(Topic::FloorLoads)));
        }
        out
    }
}

fn unit(d: LoadDirection) -> [f64; 3] {
    match d {
        LoadDirection::Gravity => [0.0, 0.0, -1.0],
        LoadDirection::GlobalX => [1.0, 0.0, 0.0],
        LoadDirection::GlobalY => [0.0, 1.0, 0.0],
        _ => [0.0, 0.0, 1.0],
    }
}

/// The mean pressure of a load over the area: its value, or for a linear
/// load the value at the polygon's centroid (exact for a linear field).
fn mean_pressure(l: &keystone_core::LoadAreaLoad, dist: &AreaDistribution) -> f64 {
    match &l.linear {
        None => l.value,
        Some(f) => {
            let (_, c) = super::geometry::area_centroid(&dist.layout.poly);
            f.value_at(dist.layout.plane.to_3d(c)).unwrap_or(0.0)
        }
    }
}

fn is_mine(g: Option<GeneratedBy>) -> bool {
    g.and_then(GeneratedBy::load_area).is_some()
}

/// Distributes every load area of the model (does not change the model).
pub fn compute(model: &Model) -> Generation {
    let mut out = Generation::default();
    for (id, area) in model.load_areas.iter() {
        let mut report = AreaReport {
            id,
            name: area.name.clone(),
            area: 0.0,
            method: area.distribution,
            error: None,
            warnings: Vec::new(),
            frames: 0,
            joints: 0,
            totals: Vec::new(),
        };
        let problems = area.problems(model);
        let dist = if problems.is_empty() { distribute(model, area) } else { Err(problems.join("; ")) };
        match dist {
            Err(e) => report.error = Some(e),
            Ok(dist) => {
                let (frames, joints) = loads(id, area, &dist, model);
                report.area = dist.layout.area;
                report.method = dist.method;
                report.warnings = dist.warnings.clone();
                report.frames = dist.frames.len();
                report.joints = dist.joints.len();
                let n = dist.layout.plane.n;
                for l in &area.loads {
                    if !model.patterns.contains(l.pattern) || report.totals.iter().any(|t| t.pattern == l.pattern) {
                        continue;
                    }
                    // Resultants of the pattern: from the pressures and from the loads.
                    let mut applied = [0.0; 3];
                    for m in area.loads.iter().filter(|m| m.pattern == l.pattern) {
                        let (u, f) = match m.direction {
                            LoadDirection::Local3 => (n, 1.0),
                            d => {
                                let u = unit(d);
                                let f = if m.projected { (u[0] * n[0] + u[1] * n[1] + u[2] * n[2]).abs() } else { 1.0 };
                                (u, f)
                            }
                        };
                        for c in 0..3 {
                            applied[c] += mean_pressure(m, &dist) * f * dist.layout.area * u[c];
                        }
                    }
                    let mut distributed = [0.0; 3];
                    for fl in frames.iter().filter(|x| x.pattern == l.pattern) {
                        if let FrameLoadKind::Distributed { direction, start, end, value_start, value_end } = fl.kind {
                            let len = dist.frame_lengths.get(&fl.frame).copied().unwrap_or(0.0);
                            let u = unit(direction);
                            for c in 0..3 {
                                distributed[c] += 0.5 * (value_start + value_end) * (end - start) * len * u[c];
                            }
                        }
                    }
                    for jl in joints.iter().filter(|x| x.pattern == l.pattern) {
                        for c in 0..3 {
                            distributed[c] += jl.values[c];
                        }
                    }
                    let mag = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                    report.totals.push(PatternTotal { pattern: l.pattern, applied: mag(applied), distributed: mag(distributed) });
                }
                out.frame_loads.extend(frames);
                out.joint_loads.extend(joints);
                // Free loads listing this load area, carried by its distribution.
                let free = super::free::free_loads(model, id, &dist);
                report.warnings.extend(free.warnings);
                let mag = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                for (pattern, applied, distributed) in free.totals {
                    match report.totals.iter_mut().find(|t| t.pattern == pattern) {
                        Some(t) => {
                            t.applied += mag(applied);
                            t.distributed += mag(distributed);
                        }
                        None => report.totals.push(PatternTotal { pattern, applied: mag(applied), distributed: mag(distributed) }),
                    }
                }
                out.frame_loads.extend(free.frame_loads);
                out.joint_loads.extend(free.joint_loads);
                out.distributions.insert(id, dist);
            }
        }
        out.reports.push(report);
    }
    out
}

/// True when the generated loads in the model differ from what the load
/// areas give now (geometry, frames, loads or patterns changed since the
/// last update), including generated loads of deleted load areas.
pub fn is_stale(model: &Model) -> bool {
    let has_generated = model.frame_loads.iter().any(|l| is_mine(l.generated)) || model.joint_loads.iter().any(|l| is_mine(l.generated));
    if model.load_areas.is_empty() {
        return has_generated;
    }
    let fresh = compute(model);
    !same(model, &fresh)
}

fn same(model: &Model, g: &Generation) -> bool {
    model.frame_loads.iter().filter(|l| is_mine(l.generated)).eq(g.frame_loads.iter())
        && model.joint_loads.iter().filter(|l| is_mine(l.generated)).eq(g.joint_loads.iter())
}

/// What [`apply`] did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Applied {
    /// False when the model already held exactly these loads.
    pub changed: bool,
    pub frame_loads: usize,
    pub joint_loads: usize,
    pub load_areas: usize,
}

/// Replaces the generated loads of the model with those of `g`.
pub fn apply(model: &mut Model, g: &Generation) -> Applied {
    let mut out = Applied {
        changed: false,
        frame_loads: g.frame_loads.len(),
        joint_loads: g.joint_loads.len(),
        load_areas: g.distributions.len(),
    };
    if same(model, g) {
        return out;
    }
    out.changed = true;
    model.frame_loads.retain(|l| !is_mine(l.generated));
    model.joint_loads.retain(|l| !is_mine(l.generated));
    model.frame_loads.extend(g.frame_loads.iter().cloned());
    model.joint_loads.extend(g.joint_loads.iter().cloned());
    out
}

/// Distributes every load area and writes the loads into the model.
pub fn update(model: &mut Model) -> (Generation, Applied) {
    let g = compute(model);
    let applied = apply(model, &g);
    (g, applied)
}
