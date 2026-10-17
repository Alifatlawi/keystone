//! Tributary floor areas of columns and beams, found from the floor load
//! areas and the shell areas that carry reducible live loads.
//!
//! * **Floors** are the pieces carrying such loads (a load area or a shell
//!   area, each once, with the sum of its reducible live pressures as L0),
//!   grouped into levels by elevation (pieces within 0.25 m form a level).
//! * **Beams** take what each piece sends them for a unit pressure by the
//!   method that distributes its loads ([`crate::area_to_frame::distribute`];
//!   shell areas as two-way panels). A beam that receives load from a piece
//!   with a side carried by no frame (a cantilever slab) or that has a free
//!   end is a member of KLL = 1; other beams KLL = 2 (Table 4.7-1).
//! * **Columns** (vertical frames) take, at each level they reach, the part
//!   of the floor nearer to them than to any other column, wall or support
//!   (the plan Voronoi cell, exact by polygon overlap), and the sum over the
//!   levels from the column's top upwards along its column line (the
//!   vertical frames above it at the same plan position). A cell that the
//!   floor's outer edge crosses more than 0.5 m from the column belongs to
//!   an edge column with a cantilever slab (KLL = 3), or a corner column
//!   when the edge turns inside the cell (KLL = 2); otherwise KLL = 4.
//!
//! A column object that runs through several floors counts the floors from
//! its top upwards only (the lower part then gets less reduction than it
//! could: conservative). Openings are subtracted from the column cells.

use super::asce7::ElementKind;
use super::{LiveReduction, PatternUse};
use crate::area_to_frame::{Receiver, distribute};
use keystone_core::polygon::{P2, overlap_moments};
use keystone_core::{ActionCategory, AreaId, AreaLoadKind, Distribution, FrameId, JointId, LoadArea, LoadAreaId, LoadDirection, Model, PatternId};
use std::collections::{BTreeMap, BTreeSet};

/// Pieces whose elevations differ by less than this form one level (m).
const LEVEL_GAP: f64 = 0.25;
/// Elevation tolerance for frame ends at a level (m).
const Z_TOL: f64 = 0.05;
/// A floor edge closer than this to a column is at the column (no cantilever), m.
const EDGE_AT_COLUMN: f64 = 0.5;
/// Spacing of the points standing for a wall's top edge (m).
const WALL_STEP: f64 = 0.5;

/// What a member is for the reduction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MemberRole {
    Column,
    Beam,
}

impl MemberRole {
    pub fn label(self) -> &'static str {
        match self {
            Self::Column => "column",
            Self::Beam => "beam",
        }
    }
}

/// The tributary data of one member.
#[derive(Debug, Clone, PartialEq)]
pub struct Tributary {
    pub role: MemberRole,
    /// Floor area (m²), summed over the floors supported.
    pub area: f64,
    /// Floors with live load supported.
    pub floors: u32,
    /// Largest floor live load on the area (Pa).
    pub l0: f64,
    /// ASCE 7-22 Table 4.7-1 element.
    pub kind: ElementKind,
    /// Action categories of the reducible loads carried.
    pub categories: Vec<ActionCategory>,
    /// Some of the load is garage / heavy live load.
    pub has_garage: bool,
    /// Roof area carrying roof live load (m²), its largest load (Pa) and the
    /// flattest slope's rise F (inches per foot).
    pub roof_area: f64,
    pub roof_l0: f64,
    pub roof_rise: f64,
}

impl Tributary {
    pub fn empty(role: MemberRole) -> Self {
        Self {
            role,
            area: 0.0,
            floors: 0,
            l0: 0.0,
            kind: match role {
                MemberRole::Column => ElementKind::Column,
                MemberRole::Beam => ElementKind::Beam,
            },
            categories: Vec::new(),
            has_garage: false,
            roof_area: 0.0,
            roof_l0: 0.0,
            roof_rise: f64::INFINITY,
        }
    }

    fn add_categories(&mut self, cats: &[ActionCategory]) {
        for c in cats {
            if !self.categories.contains(c) {
                self.categories.push(*c);
            }
        }
    }
}

/// Column (vertical frame) or beam (any other frame).
pub fn role(model: &Model, frame: FrameId) -> Option<MemberRole> {
    model.frames.get(frame)?;
    let (a, b) = model.frame_endpoints(frame);
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if len <= 0.0 {
        return None;
    }
    Some(if d[0].hypot(d[1]) < 1.0e-3 * len { MemberRole::Column } else { MemberRole::Beam })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Object {
    LoadArea(LoadAreaId),
    Area(AreaId),
}

/// A floor or roof piece carrying reducible live load.
#[derive(Debug, Clone)]
struct Piece {
    object: Object,
    joints: Vec<JointId>,
    poly: Vec<P2>,
    z: f64,
    floor_l0: f64,
    roof_l0: f64,
    categories: Vec<ActionCategory>,
    garage: bool,
    /// Rise in inches per foot (12·tan of the slope).
    rise: f64,
}

/// The pressure (Pa, magnitude) of a gravity-like load.
fn pressure(direction: LoadDirection, values: &[f64]) -> Option<f64> {
    matches!(direction, LoadDirection::Gravity | LoadDirection::GlobalZ | LoadDirection::Local3)
        .then(|| values.iter().fold(0.0_f64, |m, v| m.max(v.abs())))
}

fn plane_rise(model: &Model, joints: &[JointId]) -> Option<(f64, f64)> {
    let pts: Vec<[f64; 3]> = joints.iter().map(|&j| model.joints.get(j).map(|x| x.position)).collect::<Option<_>>()?;
    let n = pts.len();
    if n < 3 {
        return None;
    }
    // Newell's normal.
    let mut nn = [0.0; 3];
    for k in 0..n {
        let (p, q) = (pts[k], pts[(k + 1) % n]);
        nn[0] += (p[1] - q[1]) * (p[2] + q[2]);
        nn[1] += (p[2] - q[2]) * (p[0] + q[0]);
        nn[2] += (p[0] - q[0]) * (p[1] + q[1]);
    }
    let h = nn[0].hypot(nn[1]);
    let z = pts.iter().map(|p| p[2]).sum::<f64>() / n as f64;
    if nn[2].abs() <= 1e-9 * (h + nn[2].abs()) {
        return Some((z, f64::INFINITY));
    }
    Some((z, 12.0 * h / nn[2].abs()))
}

/// Pieces carrying reducible live loads (generated patterns of the pattern
/// live load generator are copies of a source pattern and are skipped).
fn pieces(model: &Model, s: &LiveReduction) -> Vec<Piece> {
    let mut by_object: BTreeMap<Object, Piece> = BTreeMap::new();
    let use_of = |p: PatternId| -> Option<PatternUse> {
        if model.pattern_owner(p).is_some() {
            return None;
        }
        s.pattern_use(model, p)
    };
    let mut add = |object: Object, joints: &[JointId], pattern: PatternId, p: f64| {
        let Some(u) = use_of(pattern) else { return };
        let Some((z, rise)) = plane_rise(model, joints) else { return };
        let piece = by_object.entry(object).or_insert_with(|| Piece {
            object,
            joints: joints.to_vec(),
            poly: joints.iter().map(|&j| {
                let q = model.joints[j].position;
                [q[0], q[1]]
            }).collect(),
            z,
            floor_l0: 0.0,
            roof_l0: 0.0,
            categories: Vec::new(),
            garage: false,
            rise,
        });
        match u {
            PatternUse::Roof => piece.roof_l0 += p,
            PatternUse::Floor | PatternUse::Garage => {
                piece.floor_l0 += p;
                piece.garage |= u == PatternUse::Garage;
            }
        }
        let c = model.patterns[pattern].category();
        if !piece.categories.contains(&c) {
            piece.categories.push(c);
        }
    };
    for (id, la) in model.load_areas.iter() {
        for l in &la.loads {
            let values: Vec<f64> = match &l.linear {
                Some(f) => f.values.to_vec(),
                None => vec![l.value],
            };
            if let Some(p) = pressure(l.direction, &values) {
                add(Object::LoadArea(id), &la.joints, l.pattern, p);
            }
        }
    }
    for l in model.area_loads.iter() {
        let Some(area) = model.areas.get(l.area) else { continue };
        let p = match &l.kind {
            AreaLoadKind::Uniform { direction, value } => pressure(*direction, &[*value]),
            AreaLoadKind::Linear { direction, values, .. } => pressure(*direction, values),
            _ => None,
        };
        if let Some(p) = p {
            add(Object::Area(l.area), &area.joints, l.pattern, p);
        }
    }
    // Floors must be about level (roofs may slope): a floor piece steeper
    // than 1:4 is left out.
    by_object.into_values().filter(|p| p.poly.len() >= 3 && (p.floor_l0 == 0.0 || p.rise <= 3.0) && p.rise.is_finite()).collect()
}

/// Levels: indexes of the pieces of each, and its elevation.
fn levels(pieces: &[Piece]) -> Vec<(f64, Vec<usize>)> {
    let mut order: Vec<usize> = (0..pieces.len()).collect();
    order.sort_by(|&a, &b| pieces[a].z.total_cmp(&pieces[b].z));
    let mut out: Vec<(f64, Vec<usize>)> = Vec::new();
    for k in order {
        match out.last_mut() {
            Some((_, v)) if pieces[k].z - pieces[*v.last().unwrap()].z <= LEVEL_GAP => v.push(k),
            _ => out.push((0.0, vec![k])),
        }
    }
    for (z, v) in &mut out {
        *z = v.iter().map(|&k| pieces[k].z).sum::<f64>() / v.len() as f64;
    }
    out
}

/// A vertical frame.
#[derive(Debug, Clone, Copy)]
struct Column {
    frame: FrameId,
    xy: P2,
    line: (i64, i64),
    bottom: f64,
    top: f64,
}

fn line_key(xy: P2) -> (i64, i64) {
    ((xy[0] * 1000.0).round() as i64, (xy[1] * 1000.0).round() as i64)
}

fn columns(model: &Model) -> Vec<Column> {
    model
        .frames
        .ids()
        .filter(|&f| role(model, f) == Some(MemberRole::Column))
        .map(|f| {
            let (a, b) = model.frame_endpoints(f);
            let xy = [a[0], a[1]];
            Column { frame: f, xy, line: line_key(xy), bottom: a[2].min(b[2]), top: a[2].max(b[2]) }
        })
        .collect()
}

/// Clips a convex polygon to the half-plane of points nearer to `a` than to `b`.
fn clip_nearer(poly: &[P2], a: P2, b: P2) -> Vec<P2> {
    let n = [b[0] - a[0], b[1] - a[1]];
    let m = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
    let side = |p: P2| (p[0] - m[0]) * n[0] + (p[1] - m[1]) * n[1];
    let mut out = Vec::with_capacity(poly.len() + 1);
    for k in 0..poly.len() {
        let (p, q) = (poly[k], poly[(k + 1) % poly.len()]);
        let (sp, sq) = (side(p), side(q));
        if sp <= 0.0 {
            out.push(p);
        }
        if (sp < 0.0 && sq > 0.0) || (sp > 0.0 && sq < 0.0) {
            let t = sp / (sp - sq);
            out.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
        }
    }
    out
}

/// The Voronoi cell of `sites[i]` inside `bounds` (a convex polygon).
fn cell(sites: &[P2], i: usize, bounds: &[P2]) -> Vec<P2> {
    let s = sites[i];
    let d2 = |p: P2| (p[0] - s[0]).powi(2) + (p[1] - s[1]).powi(2);
    let mut others: Vec<usize> = (0..sites.len()).filter(|&j| j != i && d2(sites[j]) > 1e-12).collect();
    others.sort_by(|&a, &b| d2(sites[a]).total_cmp(&d2(sites[b])));
    let mut poly = bounds.to_vec();
    for j in others {
        // Sites further than twice the cell's radius cannot cut it.
        let r2 = poly.iter().map(|&p| d2(p)).fold(0.0_f64, f64::max);
        if d2(sites[j]) > 4.0 * r2 {
            break;
        }
        poly = clip_nearer(&poly, s, sites[j]);
        if poly.len() < 3 {
            return Vec::new();
        }
    }
    poly
}

/// The part of segment p–q inside the convex polygon `c` (Cyrus–Beck).
fn clip_segment(p: P2, q: P2, c: &[P2]) -> Option<(P2, P2)> {
    let ccw = keystone_core::polygon::signed_area(c) > 0.0;
    let d = [q[0] - p[0], q[1] - p[1]];
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for k in 0..c.len() {
        let (a, b) = (c[k], c[(k + 1) % c.len()]);
        let e = [b[0] - a[0], b[1] - a[1]];
        // Inward normal.
        let nrm = if ccw { [-e[1], e[0]] } else { [e[1], -e[0]] };
        let num = nrm[0] * (p[0] - a[0]) + nrm[1] * (p[1] - a[1]);
        let den = nrm[0] * d[0] + nrm[1] * d[1];
        if den.abs() < 1e-14 {
            if num < 0.0 {
                return None;
            }
        } else {
            let t = -num / den;
            if den > 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
        if t0 > t1 {
            return None;
        }
    }
    (t1 - t0 > 1e-9).then(|| ([p[0] + t0 * d[0], p[1] + t0 * d[1]], [p[0] + t1 * d[0], p[1] + t1 * d[1]]))
}

/// What one column line takes at one level.
#[derive(Debug, Clone, Default)]
struct AtLevel {
    floor: f64,
    roof: f64,
    l0: f64,
    roof_l0: f64,
    rise: Option<f64>,
    categories: Vec<ActionCategory>,
    garage: bool,
    kind: Option<ElementKind>,
}

/// The table 4.7-1 kind of a column from the floor's outer edges in its cell.
fn column_kind(site: P2, c: &[P2], outer: &[(P2, P2)]) -> ElementKind {
    let mut cantilever = false;
    let mut dirs: Vec<P2> = Vec::new();
    for &(p, q) in outer {
        if let Some((a, b)) = clip_segment(p, q, c) {
            cantilever |= keystone_core::polygon::point_segment(site, a, b).0 > EDGE_AT_COLUMN;
            let l = (b[0] - a[0]).hypot(b[1] - a[1]);
            dirs.push([(b[0] - a[0]) / l, (b[1] - a[1]) / l]);
        }
    }
    // The floor edge passes the column further out than at its face: the
    // slab cantilevers there (on one side is enough).
    if !cantilever {
        return ElementKind::Column;
    }
    let corner = dirs.iter().any(|u| dirs.iter().any(|v| (u[0] * v[1] - u[1] * v[0]).abs() > 0.5));
    if corner { ElementKind::CornerColumnCantilever } else { ElementKind::EdgeColumnCantilever }
}

fn more_severe(a: Option<ElementKind>, b: ElementKind) -> ElementKind {
    match a {
        Some(a) if a.kll() <= b.kll() => a,
        _ => b,
    }
}

/// Tributary data of every column and beam that carries reducible live
/// load, and notes on what could not be found.
pub fn tributaries(model: &Model, s: &LiveReduction) -> (BTreeMap<FrameId, Tributary>, Vec<String>) {
    let mut out: BTreeMap<FrameId, Tributary> = BTreeMap::new();
    let mut notes = Vec::new();
    let pieces = pieces(model, s);
    if pieces.is_empty() {
        notes.push("no floor load area or shell area carries a reducible live load: no tributary areas were found".into());
        return (out, notes);
    }

    // ---- beams: what each piece sends them for a unit pressure --------------
    for piece in &pieces {
        let la = match piece.object {
            Object::LoadArea(id) => model.load_areas[id].clone(),
            Object::Area(_) => LoadArea::new("slab", piece.joints.clone(), Distribution::TwoWay, Vec::new()),
        };
        let Ok(dist) = distribute(model, &la) else { continue };
        let cantilever_slab = !dist.joints.is_empty() || dist.regions.iter().any(|r| matches!(r.receiver, Receiver::Joints(..)));
        for (&f, pcs) in &dist.frames {
            if role(model, f) != Some(MemberRole::Beam) {
                continue;
            }
            let len = dist.frame_lengths.get(&f).copied().unwrap_or(0.0);
            let a: f64 = pcs.iter().map(|p| 0.5 * (p.w0 + p.w1) * (p.r1 - p.r0) * len).sum();
            if a <= 0.0 {
                continue;
            }
            let t = out.entry(f).or_insert_with(|| Tributary::empty(MemberRole::Beam));
            if piece.floor_l0 > 0.0 {
                t.area += a;
                t.floors = 1;
                t.l0 = t.l0.max(piece.floor_l0);
                t.has_garage |= piece.garage;
            }
            if piece.roof_l0 > 0.0 {
                t.roof_area += a;
                t.roof_l0 = t.roof_l0.max(piece.roof_l0);
                t.roof_rise = t.roof_rise.min(piece.rise);
            }
            t.add_categories(&piece.categories);
            if cantilever_slab {
                t.kind = ElementKind::Other;
            }
        }
    }
    // Cantilever beams: an end joint that nothing else holds.
    let mut held: BTreeMap<JointId, usize> = BTreeMap::new();
    for f in model.frames.values() {
        *held.entry(f.joint_i).or_default() += 1;
        *held.entry(f.joint_j).or_default() += 1;
    }
    for a in model.areas.values() {
        for &j in &a.joints {
            *held.entry(j).or_default() += 1;
        }
    }
    for (&f, t) in out.iter_mut() {
        let fr = &model.frames[f];
        let free = |j: JointId| {
            let jt = &model.joints[j];
            held.get(&j).copied().unwrap_or(0) <= 1 && !jt.restraint.iter().any(|&r| r) && jt.spring.iter().all(|&k| k == 0.0)
        };
        if free(fr.joint_i) || free(fr.joint_j) {
            t.kind = ElementKind::Other;
        }
    }

    // ---- columns: plan Voronoi cells per level ------------------------------
    let cols = columns(model);
    if cols.is_empty() {
        return (out, notes);
    }
    let lv = levels(&pieces);
    // Outer edges of each level: piece edges no other piece of the level shares.
    let mut at: BTreeMap<((i64, i64), usize), AtLevel> = BTreeMap::new();
    let walls: Vec<&keystone_core::Area> =
        model.areas.values().filter(|a| plane_rise(model, &a.joints).is_some_and(|(_, r)| r > 12.0 * 5.0)).collect();
    for (li, (z, idx)) in lv.iter().enumerate() {
        let mut sites: Vec<P2> = Vec::new();
        let mut keys: Vec<Option<(i64, i64)>> = Vec::new();
        let mut seen: BTreeSet<(i64, i64)> = BTreeSet::new();
        for c in &cols {
            if c.bottom < z - Z_TOL && c.top >= z - Z_TOL && seen.insert(c.line) {
                sites.push(c.xy);
                keys.push(Some(c.line));
            }
        }
        if sites.is_empty() {
            continue;
        }
        // Walls ending at the level, as points along their top edge.
        for w in &walls {
            let n = w.joints.len();
            for k in 0..n {
                let (p, q) = (model.joints[w.joints[k]].position, model.joints[w.joints[(k + 1) % n]].position);
                if (p[2] - z).abs() > LEVEL_GAP || (q[2] - z).abs() > LEVEL_GAP {
                    continue;
                }
                let len = (q[0] - p[0]).hypot(q[1] - p[1]);
                let steps = (len / WALL_STEP).ceil().max(1.0) as usize;
                for s in 0..=steps {
                    let t = s as f64 / steps as f64;
                    let xy = [p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])];
                    if !seen.contains(&line_key(xy)) {
                        sites.push(xy);
                        keys.push(None);
                    }
                }
            }
        }
        // Supports at the level that are not columns.
        for j in model.joints.values() {
            if j.restraint[2] && (j.position[2] - z).abs() <= Z_TOL && !seen.contains(&line_key([j.position[0], j.position[1]])) {
                sites.push([j.position[0], j.position[1]]);
                keys.push(None);
            }
        }
        // Bounds and outer edges.
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        let mut edges: BTreeMap<(JointId, JointId), (usize, (P2, P2))> = BTreeMap::new();
        for &k in idx {
            let p = &pieces[k];
            for q in &p.poly {
                lo = [lo[0].min(q[0]), lo[1].min(q[1])];
                hi = [hi[0].max(q[0]), hi[1].max(q[1])];
            }
            let n = p.joints.len();
            for e in 0..n {
                let (a, b) = (p.joints[e], p.joints[(e + 1) % n]);
                let key = if a < b { (a, b) } else { (b, a) };
                edges.entry(key).or_insert((0, (p.poly[e], p.poly[(e + 1) % n]))).0 += 1;
            }
        }
        for s in &sites {
            lo = [lo[0].min(s[0]), lo[1].min(s[1])];
            hi = [hi[0].max(s[0]), hi[1].max(s[1])];
        }
        let pad = 1.0 + 0.1 * (hi[0] - lo[0]).max(hi[1] - lo[1]);
        let bounds = vec![[lo[0] - pad, lo[1] - pad], [hi[0] + pad, lo[1] - pad], [hi[0] + pad, hi[1] + pad], [lo[0] - pad, hi[1] + pad]];
        let outer: Vec<(P2, P2)> = edges.values().filter(|(n, _)| *n == 1).map(|(_, e)| *e).collect();
        let openings: Vec<Vec<P2>> = model
            .openings
            .values()
            .filter_map(|o| {
                let (oz, _) = plane_rise(model, &o.joints)?;
                ((oz - z).abs() <= LEVEL_GAP).then(|| o.joints.iter().map(|&j| [model.joints[j].position[0], model.joints[j].position[1]]).collect())
            })
            .collect();
        for (i, key) in keys.iter().enumerate() {
            let Some(key) = key else { continue };
            let c = cell(&sites, i, &bounds);
            if c.len() < 3 {
                continue;
            }
            let mut a = AtLevel::default();
            for &k in idx {
                let p = &pieces[k];
                let (ov, _, _) = overlap_moments(&c, &p.poly, 1e-9);
                let ov = ov.abs();
                if ov <= 1e-9 {
                    continue;
                }
                if p.floor_l0 > 0.0 {
                    a.floor += ov;
                    a.l0 = a.l0.max(p.floor_l0);
                    a.garage |= p.garage;
                }
                if p.roof_l0 > 0.0 {
                    a.roof += ov;
                    a.roof_l0 = a.roof_l0.max(p.roof_l0);
                    a.rise = Some(a.rise.map_or(p.rise, |r: f64| r.min(p.rise)));
                }
                for cat in &p.categories {
                    if !a.categories.contains(cat) {
                        a.categories.push(*cat);
                    }
                }
            }
            for o in &openings {
                let (ov, _, _) = overlap_moments(&c, o, 1e-9);
                let ov = ov.abs();
                if a.floor > 0.0 {
                    a.floor = (a.floor - ov).max(0.0);
                } else if a.roof > 0.0 {
                    a.roof = (a.roof - ov).max(0.0);
                }
            }
            if a.floor > 0.0 || a.roof > 0.0 {
                a.kind = Some(column_kind(sites[i], &c, &outer));
                at.insert((*key, li), a);
            }
        }
    }
    // Each column: the levels from its top upwards along its line.
    let mut by_line: BTreeMap<(i64, i64), Vec<&Column>> = BTreeMap::new();
    for c in &cols {
        by_line.entry(c.line).or_default().push(c);
    }
    for c in &cols {
        let line = &by_line[&c.line];
        let mut top = c.top;
        while let Some(next) = line.iter().find(|o| (o.bottom - top).abs() <= Z_TOL && o.top > top + Z_TOL) {
            top = next.top;
        }
        let mut t = Tributary::empty(MemberRole::Column);
        let mut kind: Option<ElementKind> = None;
        for (li, (z, _)) in lv.iter().enumerate() {
            if *z < c.top - Z_TOL || *z > top + Z_TOL {
                continue;
            }
            let Some(a) = at.get(&(c.line, li)) else { continue };
            if a.floor > 0.0 {
                t.area += a.floor;
                t.floors += 1;
                t.l0 = t.l0.max(a.l0);
                t.has_garage |= a.garage;
            }
            if a.roof > 0.0 {
                t.roof_area += a.roof;
                t.roof_l0 = t.roof_l0.max(a.roof_l0);
                t.roof_rise = t.roof_rise.min(a.rise.unwrap_or(0.0));
            }
            t.add_categories(&a.categories);
            if let Some(k) = a.kind {
                kind = Some(more_severe(kind, k));
            }
        }
        if t.area > 0.0 || t.roof_area > 0.0 {
            t.kind = kind.unwrap_or(ElementKind::Column);
            out.insert(c.frame, t);
        }
    }
    (out, notes)
}
