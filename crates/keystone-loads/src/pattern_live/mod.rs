//! Pattern (skip) live loading: the loads of a live load pattern arranged
//! span by span (EN 1992-1-1 5.1.3: alternate spans, any two adjacent spans;
//! ACI 318-19 6.4.2: the span and alternate spans, adjacent spans only;
//! two-way floors also as a checkerboard of panels), one generated pattern
//! and case per arrangement, enveloped with the fully loaded case.
//!
//! **Spans.** The loads of the source pattern are split into units: the
//! pattern's entries on floor load areas, its shell area loads and its own
//! frame loads (not those a load area generated). Each unit has a plan
//! position (centroid) and a level (units within 0.25 m of elevation). At a
//! level, the support lines are the plan coordinates of the columns
//! (vertical frames reaching the level) and of the supported joints there;
//! the span of a unit along X is the interval between support lines its
//! centroid lies in (span k between the k-th and (k+1)-th line; numbered
//! from 1 for the first span between two lines). A unit on a support line
//! (a beam along a grid line) belongs to the spans on both sides: it is
//! loaded when either of them is.
//!
//! **Arrangements** (each only where it differs from all spans loaded and
//! from the others): alternate spans along X (odd, even), along Y, a
//! checkerboard of panels (when both directions have two spans or more and
//! the option is on), and any two adjacent spans along X and along Y (rules
//! with adjacent spans, three spans or more). With "each floor on its own"
//! (ACI 318-19 6.4.1) the arrangements are made per level with the other
//! floors unloaded; otherwise the same arrangement loads every floor.
//!
//! Joint loads, imposed displacements and free loads of the source pattern
//! have no span: they are copied into every arrangement (with a note).

mod generate;

#[cfg(test)]
mod tests;

pub use generate::{Applied, apply, remove};

use keystone_core::polygon::P2;
use keystone_core::{AreaLoadKind, CaseId, FloorArrangement, LivePatternSet, LoadAreaId, LoadCaseKind, Model, PatternId};
use std::collections::BTreeSet;

/// Units within this elevation difference form one level (m).
const LEVEL_GAP: f64 = 0.25;
/// Support lines closer than this are one line; a unit this close to a line is on it (m).
const LINE_TOL: f64 = 0.05;

/// What a unit of the source pattern's loads is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnitKind {
    /// The entry `index` of `area`'s loads.
    LoadArea { area: LoadAreaId, index: usize },
    /// The shell area load at `index` of `Model::area_loads`.
    AreaLoad(usize),
    /// The frame load at `index` of `Model::frame_loads`.
    FrameLoad(usize),
}

/// The span of a unit along one axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Span {
    /// Inside span k.
    In(usize),
    /// On support line b: between spans b and b + 1.
    On(usize),
    /// No support lines along this axis.
    None,
}

impl Span {
    fn touches(self, spans: &[usize]) -> bool {
        match self {
            Span::In(s) => spans.contains(&s),
            Span::On(b) => spans.contains(&b) || spans.contains(&(b + 1)),
            Span::None => true,
        }
    }

    fn parity(self, p: usize) -> bool {
        match self {
            Span::In(s) => s % 2 == p,
            Span::On(_) | Span::None => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    pub kind: UnitKind,
    pub xy: P2,
    pub z: f64,
    pub level: usize,
    pub x: Span,
    pub y: Span,
}

/// One load arrangement.
#[derive(Debug, Clone, PartialEq)]
pub struct Arrangement {
    /// Short name added to the source pattern's name ("X odd", "+3.50 C1").
    pub suffix: String,
    /// What is loaded, for the case description and the trace.
    pub title: String,
    /// Indexes into [`Plan::units`] of the loaded units.
    pub loaded: Vec<usize>,
}

/// What [`compute`] found.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub source: PatternId,
    pub source_name: String,
    /// The linear static case that applies the source pattern alone (factor 1).
    pub source_case: Option<CaseId>,
    pub units: Vec<Unit>,
    /// Elevations of the levels.
    pub levels: Vec<f64>,
    /// Spans found along X and Y at each level (numbers of the spans with loads).
    pub spans: Vec<(Vec<usize>, Vec<usize>)>,
    pub arrangements: Vec<Arrangement>,
    /// Loads without a span, copied into every arrangement.
    pub fixed: usize,
    pub notes: Vec<String>,
}

impl Plan {
    /// The calculation record: levels, spans and what each arrangement loads.
    pub fn trace_lines(&self) -> Vec<String> {
        let mut out = vec![format!("Source pattern {}: {} load unit(s) on {} level(s)", self.source_name, self.units.len(), self.levels.len())];
        for (k, z) in self.levels.iter().enumerate() {
            let (sx, sy) = &self.spans[k];
            out.push(format!("Level {z:+.2} m: spans along X {}, along Y {}", list(sx), list(sy)));
        }
        for a in &self.arrangements {
            out.push(format!("{}: {}", a.suffix, a.title));
        }
        out.extend(self.notes.iter().cloned());
        out
    }
}

fn list(v: &[usize]) -> String {
    if v.is_empty() { "none".into() } else { v.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ") }
}

/// The case that applies `pattern` alone with factor 1.
pub fn source_case(model: &Model, pattern: PatternId) -> Option<CaseId> {
    model.cases.iter().find_map(|(id, c)| match &c.kind {
        LoadCaseKind::LinearStatic { loads, .. } if loads.len() == 1 && loads[0].pattern == pattern && loads[0].factor == 1.0 => Some(id),
        _ => None,
    })
}

fn centroid(model: &Model, joints: &[keystone_core::JointId]) -> Option<(P2, f64)> {
    let pts: Vec<[f64; 3]> = joints.iter().map(|&j| model.joints.get(j).map(|x| x.position)).collect::<Option<_>>()?;
    if pts.is_empty() {
        return None;
    }
    let xy: Vec<P2> = pts.iter().map(|p| [p[0], p[1]]).collect();
    let (a, c) = keystone_core::polygon::area_centroid(&xy);
    let z = pts.iter().map(|p| p[2]).sum::<f64>() / pts.len() as f64;
    let c = if a.abs() > 1e-12 { c } else { [xy.iter().map(|p| p[0]).sum::<f64>() / xy.len() as f64, xy.iter().map(|p| p[1]).sum::<f64>() / xy.len() as f64] };
    Some((c, z))
}

/// Clusters sorted coordinates into lines.
fn lines(mut v: Vec<f64>) -> Vec<f64> {
    v.sort_by(f64::total_cmp);
    let mut out: Vec<Vec<f64>> = Vec::new();
    for x in v {
        match out.last_mut() {
            Some(g) if x - g[g.len() - 1] <= LINE_TOL => g.push(x),
            _ => out.push(vec![x]),
        }
    }
    out.iter().map(|g| g.iter().sum::<f64>() / g.len() as f64).collect()
}

fn span_of(x: f64, lines: &[f64]) -> Span {
    if lines.is_empty() {
        return Span::None;
    }
    if let Some(b) = lines.iter().position(|&l| (x - l).abs() <= LINE_TOL) {
        return Span::On(b);
    }
    Span::In(lines.iter().filter(|&&l| l < x).count())
}

/// Level name: the storey at that elevation, else the elevation.
fn level_name(model: &Model, z: f64) -> String {
    model.storeys.values().find(|s| (s.elevation - z).abs() <= LEVEL_GAP).map(|s| s.name.clone()).unwrap_or_else(|| format!("{z:+.2}"))
}

/// Finds the units, spans and arrangements of `set` (does not change the model).
pub fn compute(model: &Model, set: &LivePatternSet) -> Result<Plan, String> {
    let source = set.source;
    let pat = model.patterns.get(source).ok_or("the source pattern no longer exists")?;
    if !matches!(pat.category(), keystone_core::ActionCategory::Live | keystone_core::ActionCategory::Imposed(_)) {
        return Err(format!("pattern {} is not a live (imposed) load pattern", pat.name));
    }
    if model.pattern_owner(source).is_some() {
        return Err(format!("pattern {} is itself generated: arrange its source pattern instead", pat.name));
    }
    if !(set.factor > 0.0 && set.factor <= 1.0) {
        return Err("the factor on the arrangements must be greater than 0 and at most 1".into());
    }
    let mut units: Vec<Unit> = Vec::new();
    let mut add = |kind: UnitKind, at: Option<(P2, f64)>| {
        if let Some((xy, z)) = at {
            units.push(Unit { kind, xy, z, level: 0, x: Span::None, y: Span::None });
        }
    };
    for (id, la) in model.load_areas.iter() {
        for (k, l) in la.loads.iter().enumerate() {
            if l.pattern == source {
                add(UnitKind::LoadArea { area: id, index: k }, centroid(model, &la.joints));
            }
        }
    }
    for (k, l) in model.area_loads.iter().enumerate() {
        if l.pattern == source && !matches!(l.kind, AreaLoadKind::Temperature { .. } | AreaLoadKind::TemperatureGradient { .. }) {
            add(UnitKind::AreaLoad(k), model.areas.get(l.area).and_then(|a| centroid(model, &a.joints)));
        }
    }
    for (k, l) in model.frame_loads.iter().enumerate() {
        if l.pattern == source && l.generated.is_none() {
            add(UnitKind::FrameLoad(k), model.frames.get(l.frame).and_then(|f| centroid(model, &[f.joint_i, f.joint_j])));
        }
    }
    if units.is_empty() {
        return Err(format!("pattern {} has no floor load area, shell area or frame loads to arrange", pat.name));
    }
    let fixed = model.joint_loads.iter().filter(|l| l.pattern == source && l.generated.is_none()).count()
        + model.joint_displacements.iter().filter(|l| l.pattern == source).count()
        + model.free_loads.iter().filter(|l| l.pattern == source).count();
    let mut notes = Vec::new();
    if fixed > 0 {
        notes.push(format!("{fixed} joint, imposed displacement or free load(s) of {} have no span: they are in every arrangement", pat.name));
    }

    // Levels.
    let mut order: Vec<usize> = (0..units.len()).collect();
    order.sort_by(|&a, &b| units[a].z.total_cmp(&units[b].z));
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for k in order {
        match groups.last_mut() {
            Some(g) if units[k].z - units[g[g.len() - 1]].z <= LEVEL_GAP => g.push(k),
            _ => groups.push(vec![k]),
        }
    }
    let levels: Vec<f64> = groups.iter().map(|g| g.iter().map(|&k| units[k].z).sum::<f64>() / g.len() as f64).collect();
    let mut spans = Vec::new();
    for (li, g) in groups.iter().enumerate() {
        let z = levels[li];
        let reach = LEVEL_GAP;
        let mut xs = Vec::new();
        let mut ys = Vec::new();
        for f in model.frames.values() {
            let (a, b) = (model.joints[f.joint_i].position, model.joints[f.joint_j].position);
            let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
            if len <= 0.0 || (b[0] - a[0]).hypot(b[1] - a[1]) >= 1e-3 * len {
                continue;
            }
            if (a[2] - z).abs() <= reach || (b[2] - z).abs() <= reach {
                xs.push(a[0]);
                ys.push(a[1]);
            }
        }
        for j in model.joints.values() {
            if (j.position[2] - z).abs() <= reach && (j.restraint[0] || j.restraint[1] || j.restraint[2]) {
                xs.push(j.position[0]);
                ys.push(j.position[1]);
            }
        }
        let (lx, ly) = (lines(xs), lines(ys));
        let mut sx = BTreeSet::new();
        let mut sy = BTreeSet::new();
        for &k in g {
            let u = &mut units[k];
            u.level = li;
            u.x = span_of(u.xy[0], &lx);
            u.y = span_of(u.xy[1], &ly);
            if let Span::In(s) = u.x {
                sx.insert(s);
            }
            if let Span::In(s) = u.y {
                sy.insert(s);
            }
        }
        if lx.is_empty() && ly.is_empty() {
            notes.push(format!("level {z:+.2} m: no columns or supports found, so no spans: its loads stay in every arrangement"));
        }
        spans.push((sx.into_iter().collect::<Vec<_>>(), sy.into_iter().collect::<Vec<_>>()));
    }

    // Arrangements.
    let mut arrangements: Vec<Arrangement> = Vec::new();
    let mut seen: BTreeSet<Vec<usize>> = BTreeSet::new();
    let all: Vec<usize> = (0..units.len()).collect();
    seen.insert(all.clone());
    let level_sets: Vec<Option<usize>> = match set.floors {
        FloorArrangement::EachFloor => (0..levels.len()).map(Some).collect(),
        FloorArrangement::AllFloors => vec![None],
    };
    for level in level_sets {
        let on_level = |u: &Unit| level.is_none_or(|l| u.level == l);
        let (sx, sy): (Vec<usize>, Vec<usize>) = match level {
            Some(l) => spans[l].clone(),
            None => {
                let mut x: BTreeSet<usize> = BTreeSet::new();
                let mut y: BTreeSet<usize> = BTreeSet::new();
                for (a, b) in &spans {
                    x.extend(a);
                    y.extend(b);
                }
                (x.into_iter().collect(), y.into_iter().collect())
            }
        };
        let prefix = match (level, levels.len()) {
            (Some(l), n) if n > 1 => format!("{} ", level_name(model, levels[l])),
            _ => String::new(),
        };
        let where_ = match level {
            Some(l) if levels.len() > 1 => format!(", level {} ({:+.2} m), other floors unloaded", level_name(model, levels[l]), levels[l]),
            None if levels.len() > 1 => ", every floor".to_string(),
            _ => String::new(),
        };
        let mut push = |suffix: String, title: String, pred: &dyn Fn(&Unit) -> bool| {
            let loaded: Vec<usize> = units.iter().enumerate().filter(|(_, u)| on_level(u) && pred(u)).map(|(k, _)| k).collect();
            if !loaded.is_empty() && seen.insert(loaded.clone()) {
                arrangements.push(Arrangement { suffix: format!("{prefix}{suffix}"), title: format!("{title}{where_}"), loaded });
            }
        };
        // Full load of this level (each floor on its own).
        if level.is_some() && levels.len() > 1 {
            push("all".into(), "All spans loaded".into(), &|_| true);
        }
        for (axis, sp) in [("X", &sx), ("Y", &sy)] {
            if sp.len() < 2 {
                continue;
            }
            let get = move |u: &Unit| if axis == "X" { u.x } else { u.y };
            for (p, name) in [(1, "odd"), (0, "even")] {
                let loaded: Vec<usize> = sp.iter().copied().filter(|s| s % 2 == p).collect();
                push(format!("{axis} {name}"), format!("Alternate spans along {axis} loaded (spans {})", list(&loaded)), &|u| get(u).parity(p));
            }
        }
        if set.checkerboard && sx.len() >= 2 && sy.len() >= 2 {
            for p in [0, 1] {
                push(
                    format!("C{}", p + 1),
                    format!("Checkerboard of panels ({} panels loaded)", if p == 0 { "first" } else { "other" }),
                    &|u| match (u.x, u.y) {
                        (Span::In(a), Span::In(b)) => (a + b) % 2 == p,
                        _ => true,
                    },
                );
            }
        }
        if set.rule.adjacent() {
            for (axis, sp) in [("X", &sx), ("Y", &sy)] {
                if sp.len() < 3 {
                    continue;
                }
                let get = move |u: &Unit| if axis == "X" { u.x } else { u.y };
                for w in sp.windows(2).filter(|w| w[1] == w[0] + 1) {
                    let pair = [w[0], w[1]];
                    push(format!("{axis} {}-{}", w[0], w[1]), format!("Adjacent spans {} and {} along {axis} loaded", w[0], w[1]), &|u| {
                        get(u).touches(&pair)
                    });
                }
            }
        }
    }
    if arrangements.is_empty() {
        notes.push("no span arrangement differs from all spans loaded (fewer than two spans in each direction)".into());
    }
    let source_case = source_case(model, source);
    if source_case.is_none() {
        notes.push(format!("no load case applies {} alone: the envelope holds the arrangements only; add it to your combinations", pat.name));
    }
    Ok(Plan { source, source_name: pat.name.clone(), source_case, units, levels, spans, arrangements, fixed, notes })
}
