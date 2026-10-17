//! Editing the floors of a building: changing storey heights and level
//! elevations, inserting and deleting storeys, and copying the objects of a
//! storey to other storeys (also used to draw on similar floors).
//!
//! The floor levels are the base and the storey elevations
//! ([`Model::floor_levels`]); storey `k` lies between levels `k` and `k + 1`
//! and owns the floor at its top and the columns, walls and braces below
//! it. The Z grid lines follow the levels: every operation here keeps a Z
//! grid line at each level ([`ensure_level_lines`]).
//!
//! When a level moves, the model moves with it (ETABS and RFEM's Building
//! Model): everything at or above the level moves by the same amount, and
//! the joints inside a storey whose height changes move as
//! [`InnerJoints`] says. The Z grid lines, section cut planes, explicit
//! seismic and wind levels and their base elevations, and frame axes
//! reference points move the same way.

use super::*;
use super::replicate::{Xform, replicate};
use crate::loads::seismic::LevelSource;
use crate::model::Storey;
use crate::model::storeys::similar_group;

/// Where the joints inside a storey go when its height changes (RFEM's
/// "story height modification").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InnerJoints {
    /// They keep their relative position (a joint at mid-height stays at mid-height).
    #[default]
    Proportional,
    /// They keep their distance from the floor below (a column splice 1 m above the floor).
    FixedToBottom,
    /// They keep their distance from the floor above (a beam hung below the floor).
    FixedToTop,
}

impl InnerJoints {
    pub const ALL: [InnerJoints; 3] = [Self::Proportional, Self::FixedToBottom, Self::FixedToTop];

    pub fn label(self) -> &'static str {
        match self {
            Self::Proportional => "Keep their relative position",
            Self::FixedToBottom => "Keep their distance from the floor below",
            Self::FixedToTop => "Keep their distance from the floor above",
        }
    }
}

/// Maps elevations from old floor levels to new ones: a point on a level
/// (within `tol`) or outside the levels moves with the nearest level, a
/// point inside a storey as [`InnerJoints`] says. New levels may coincide
/// (a storey that collapses when it is deleted).
#[derive(Debug, Clone, PartialEq)]
pub struct LevelMap {
    pub old: Vec<f64>,
    pub new: Vec<f64>,
    pub inner: InnerJoints,
    pub tol: f64,
}

impl LevelMap {
    pub fn map(&self, z: f64) -> f64 {
        let (o, n) = (&self.old, &self.new);
        let k = o.len().min(n.len());
        if k == 0 {
            return z;
        }
        if let Some(i) = (0..k).find(|&i| (z - o[i]).abs() <= self.tol) {
            return n[i] + (z - o[i]);
        }
        if z < o[0] {
            return z + n[0] - o[0];
        }
        if z > o[k - 1] {
            return z + n[k - 1] - o[k - 1];
        }
        let Some(i) = (0..k - 1).find(|&i| z > o[i] && z < o[i + 1]) else { return z };
        let (b, t, nb, nt) = (o[i], o[i + 1], n[i], n[i + 1]);
        let prop = nb + (z - b) * (nt - nb) / (t - b);
        let inside = |v: f64| v > nb && v < nt;
        match self.inner {
            InnerJoints::Proportional => prop,
            InnerJoints::FixedToBottom => Some(nb + (z - b)).filter(|&v| inside(v)).unwrap_or(prop),
            InnerJoints::FixedToTop => Some(nt - (t - z)).filter(|&v| inside(v)).unwrap_or(prop),
        }
    }
}

/// Tolerance for "on a level": the merge tolerance, at least 0.1 mm.
pub(super) fn level_tol(model: &Model) -> f64 {
    model.merge_tolerance().max(1e-4)
}

/// Moves every elevation the model holds besides the storeys through `f`:
/// joints (when `joints`), Z grid lines, section cut planes and points,
/// explicit seismic and wind levels and base elevations, frame axes
/// reference points, result line end points.
fn map_elevations(model: &mut Model, f: &dyn Fn(f64) -> f64, joints: bool) {
    if joints {
        let ids: Vec<JointId> = model.joints.ids().collect();
        for id in ids {
            let z = model.joints[id].position[2];
            let nz = f(z);
            if nz != z {
                model.joints[id].position[2] = nz;
            }
        }
        let ids: Vec<FrameId> =
            model.frames.iter().filter(|(_, fr)| matches!(fr.axes_reference.map(|r| r.target), Some(crate::model::AxesTarget::Point(_)))).map(|(id, _)| id).collect();
        for id in ids {
            if let Some(r) = &mut model.frames[id].axes_reference {
                if let crate::model::AxesTarget::Point(p) = &mut r.target {
                    p[2] = f(p[2]);
                }
            }
        }
        // The points of linear pressures on floor load areas move with their floors.
        let ids: Vec<LoadAreaId> = model.load_areas.iter().filter(|(_, a)| a.loads.iter().any(|l| l.linear.is_some())).map(|(id, _)| id).collect();
        for id in ids {
            for l in model.load_areas[id].loads.iter_mut() {
                if let Some(lin) = &mut l.linear {
                    *lin = lin.mapped(|p| [p[0], p[1], f(p[2])]);
                }
            }
        }
    }
    map_grid_z(model, f);
    let ids: Vec<ResultLineId> = model.result_lines.ids().collect();
    for id in ids {
        let (a, b) = (f(model.result_lines[id].start[2]), f(model.result_lines[id].end[2]));
        if [a, b] != [model.result_lines[id].start[2], model.result_lines[id].end[2]] {
            model.result_lines[id].start[2] = a;
            model.result_lines[id].end[2] = b;
        }
    }
    let ids: Vec<SectionCutId> = model.section_cuts.ids().collect();
    for id in ids {
        let mut cut = model.section_cuts[id].clone();
        if let crate::model::CutDefinition::Plane { point, limit, .. } = &mut cut.definition {
            point[2] = f(point[2]);
            if let Some(l) = limit {
                for p in l.iter_mut() {
                    p[2] = f(p[2]);
                }
            }
        }
        if let crate::model::CutOrigin::Point(p) = &mut cut.origin {
            p[2] = f(p[2]);
        }
        if cut != model.section_cuts[id] {
            model.section_cuts[id] = cut;
        }
    }
    let levels = |l: &mut LevelSource| {
        if let LevelSource::User(v) = l {
            for z in v.iter_mut() {
                *z = f(*z);
            }
        }
    };
    if let Some(s) = &mut model.seismic {
        levels(&mut s.levels);
        s.base_elevation = s.base_elevation.map(f);
    }
    if let Some(w) = &mut model.wind {
        levels(&mut w.levels);
        w.base_elevation = w.base_elevation.map(f);
    }
}

/// Adds a Z grid line at every floor level that has none.
pub fn ensure_level_lines(model: &mut Model) {
    let tol = level_tol(model);
    let missing: Vec<f64> = model.floor_levels().into_iter().filter(|&l| !model.grid.z.iter().any(|&z| (z - l).abs() <= tol)).collect();
    if missing.is_empty() {
        return;
    }
    model.grid.z.extend(missing);
    model.grid.z.sort_by(|a, b| a.total_cmp(b));
}

/// Storeys from levels (base first) and the names, diaphragms and masters of `like` (same count).
fn storeys_on(levels: &[f64], like: &[Storey]) -> Vec<Storey> {
    like.iter()
        .enumerate()
        .map(|(k, s)| Storey { elevation: levels[k + 1], height: levels[k + 1] - levels[k], ..s.clone() })
        .collect()
}

fn check_levels(levels: &[f64]) -> Result<(), String> {
    if levels.iter().any(|z| !z.is_finite()) {
        return Err("An elevation is not a number".into());
    }
    if levels.windows(2).any(|w| w[1] - w[0] <= 0.0) {
        return Err("Every storey height must be positive (levels in increasing order)".into());
    }
    Ok(())
}

/// Moves the floor levels to `new_levels` (base first, one per level of
/// [`Model::floor_levels`]). With `move_model` the joints and everything
/// else at those levels move along (see the module notes), otherwise only
/// the storeys and the Z grid lines on the levels change.
pub fn move_floor_levels(model: &mut Model, new_levels: &[f64], inner: InnerJoints, move_model: bool) -> Result<(), String> {
    let old = model.floor_levels();
    if old.is_empty() {
        return Err("The model has no storeys".into());
    }
    if new_levels.len() != old.len() {
        return Err(format!("{} levels were given for {} floor levels", new_levels.len(), old.len()));
    }
    check_levels(new_levels)?;
    let tol = level_tol(model);
    let map = LevelMap { old: old.clone(), new: new_levels.to_vec(), inner, tol };
    if move_model {
        map_elevations(model, &|z| map.map(z), true);
    } else {
        // Only the Z lines on the levels follow them.
        let on_level = |z: f64| old.iter().position(|&l| (z - l).abs() <= tol).map_or(z, |i| new_levels[i]);
        map_elevations_grid_only(model, &on_level);
    }
    let like: Vec<Storey> = model.storeys_bottom_up().into_iter().map(|(_, s)| s.clone()).collect();
    model.set_storeys(storeys_on(new_levels, &like));
    ensure_level_lines(model);
    Ok(())
}

fn map_elevations_grid_only(model: &mut Model, f: &dyn Fn(f64) -> f64) {
    map_grid_z(model, f);
}

/// Moves the global Z grid lines through `f`, with their own labels,
/// hidden state and bubble ends (a labelled level keeps its label when its
/// storey moves; before, the label fell back to the automatic one).
fn map_grid_z(model: &mut Model, f: &dyn Fn(f64) -> f64) {
    let mut z: Vec<f64> = model.grid.z.iter().map(|&v| f(v)).collect();
    z.sort_by(|a, b| a.total_cmp(b));
    z.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    if z != model.grid.z {
        model.grid.z = z;
    }
    if model.grid.styles.iter().any(|s| s.axis == 2) {
        let mut styles = model.grid.styles.clone();
        for s in styles.iter_mut().filter(|s| s.axis == 2) {
            s.at = f(s.at);
        }
        // Two styles on one line (levels that met): the first one stays.
        let mut seen: Vec<f64> = Vec::new();
        styles.retain(|s| {
            if s.axis != 2 {
                return true;
            }
            if seen.iter().any(|&a| (a - s.at).abs() < 1e-9) {
                return false;
            }
            seen.push(s.at);
            true
        });
        if styles != model.grid.styles {
            model.grid.styles = styles;
        }
    }
}

/// The frames, areas and floor load areas of storey `k` lying between
/// `bottom` and `top`: all their joints in that range, not all on the floor
/// below (the floor at the top and the columns, walls and braces below it),
/// and the joints in that range (not on the floor below) that carry joint
/// loads or imposed displacements, so copying a storey copies them too.
pub fn storey_selection(model: &Model, bottom: f64, top: f64) -> Selection {
    let tol = level_tol(model);
    let belongs = |pts: &mut dyn Iterator<Item = f64>| {
        let mut any_above = false;
        for z in pts {
            if z < bottom - tol || z > top + tol {
                return false;
            }
            any_above |= z > bottom + tol;
        }
        any_above
    };
    let z = |j: JointId| model.joints[j].position[2];
    let loaded: BTreeSet<JointId> = model
        .joint_loads
        .iter()
        .filter(|l| l.generated.is_none())
        .map(|l| l.joint)
        .chain(model.joint_displacements.iter().map(|l| l.joint))
        .filter(|&j| model.joints.contains(j) && belongs(&mut std::iter::once(z(j))))
        .collect();
    Selection {
        joints: loaded,
        frames: model.frames.iter().filter(|(_, f)| belongs(&mut [z(f.joint_i), z(f.joint_j)].into_iter())).map(|(id, _)| id).collect(),
        areas: model.areas.iter().filter(|(_, a)| belongs(&mut a.joints.iter().map(|&j| z(j)))).map(|(id, _)| id).collect(),
        load_areas: model
            .load_areas
            .iter()
            .filter(|(_, a)| a.joints.iter().all(|&j| model.joints.contains(j)) && belongs(&mut a.joints.iter().map(|&j| z(j))))
            .map(|(id, _)| id)
            .collect(),
        openings: model
            .openings
            .iter()
            .filter(|(_, o)| o.joints.iter().all(|&j| model.joints.contains(j)) && belongs(&mut o.joints.iter().map(|&j| z(j))))
            .map(|(id, _)| id)
            .collect(),
    }
}

/// The frames that cross elevation `z` (one end below, the other above, by
/// more than the level tolerance).
pub fn frames_crossing_level(model: &Model, z: f64) -> Vec<FrameId> {
    let tol = level_tol(model);
    model
        .frames
        .iter()
        .filter(|(_, f)| {
            let (a, b) = (model.joints[f.joint_i].position[2], model.joints[f.joint_j].position[2]);
            a.min(b) < z - tol && a.max(b) > z + tol
        })
        .map(|(id, _)| id)
        .collect()
}

/// The shell areas with corners below and above elevation `z` (walls a new
/// level crosses; they are not divided).
pub fn areas_crossing_level(model: &Model, z: f64) -> Vec<AreaId> {
    let tol = level_tol(model);
    model
        .areas
        .iter()
        .filter(|(_, a)| {
            let zs = a.joints.iter().filter_map(|&j| model.joints.get(j)).map(|j| j.position[2]);
            let (lo, hi) = zs.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
            lo < z - tol && hi > z + tol
        })
        .map(|(id, _)| id)
        .collect()
}

/// Divides every frame crossing elevation `z` at the crossing (a joint on
/// the level, new or existing within the merge tolerance); the frame's loads
/// are shared between the pieces ([`super::mesh::split_frame`]). Returns the
/// joints on the level and the new pieces.
fn split_frames_at_level(model: &mut Model, z: f64) -> Selection {
    let mut out = Selection::default();
    let tol = model.merge_tolerance();
    for f in frames_crossing_level(model, z) {
        let (a, b) = model.frame_endpoints(f);
        let t = (z - a[2]) / (b[2] - a[2]);
        let j = model.joint_at_or_add(lerp(a, b, t), tol);
        let piece = super::mesh::split_frame(model, f, j, t);
        out.joints.insert(j);
        out.frames.insert(piece);
    }
    out
}

/// How [`insert_storeys`] makes room for the new storeys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertMode {
    /// Keep the existing storey heights: everything above the level moves up
    /// by the new storeys' heights (ETABS "keep existing story heights").
    KeepHeights,
    /// Keep the existing elevations: the new level splits the storey it lies
    /// in; nothing moves (ETABS "keep existing story elevations").
    KeepElevations,
}

/// Inserts storeys above floor level `level` (0 = the base, the number of
/// storeys = on top), from the bottom up with the given heights and names.
///
/// With [`InsertMode::KeepHeights`], everything above the level moves up by
/// the total height; the objects of the storey above that stood on the
/// level (columns, walls, braces) move up with it, so the new storeys start
/// empty — unless `copy_from` names a storey (index before the insertion)
/// whose frames and areas are copied into each new storey, stretched to its
/// height, with their loads. With [`InsertMode::KeepElevations`] a single
/// storey is inserted, `heights[0]` above the level, inside the storey above
/// it (which gets shorter); nothing moves and nothing is copied, and the
/// frames crossing the new level (columns, braces) are divided on it, so
/// each storey has its own column (the returned selection holds the joints
/// on the level and the new upper pieces). Walls crossing the level are not
/// divided ([`areas_crossing_level`] lists them).
pub fn insert_storeys(
    model: &mut Model,
    level: usize,
    heights: &[f64],
    names: &[String],
    mode: InsertMode,
    copy_from: Option<usize>,
) -> Result<Selection, String> {
    let levels = model.floor_levels();
    if levels.is_empty() {
        return Err("The model has no storeys".into());
    }
    if level >= levels.len() {
        return Err("No such floor level".into());
    }
    if heights.is_empty() || heights.len() != names.len() {
        return Err("Give a height and a name for every new storey".into());
    }
    if heights.iter().any(|h| !(*h > 0.0 && h.is_finite())) {
        return Err("Every storey height must be positive".into());
    }
    let mut storeys: Vec<Storey> = model.storeys_bottom_up().into_iter().map(|(_, s)| s.clone()).collect();
    for n in names {
        if n.trim().is_empty() {
            return Err("Every storey needs a name".into());
        }
        if storeys.iter().any(|s| s.name == n.trim()) || names.iter().filter(|m| m.trim() == n.trim()).count() > 1 {
            return Err(format!("A storey named {} exists already", n.trim()));
        }
    }
    let tol = level_tol(model);
    let at = levels[level];
    if mode == InsertMode::KeepElevations {
        if heights.len() != 1 {
            return Err("Keeping the elevations inserts one storey at a time".into());
        }
        let z = at + heights[0];
        if level + 1 >= levels.len() {
            return Err("Keeping the elevations needs a storey above to split; add storeys on top with the heights kept".into());
        }
        if z >= levels[level + 1] - tol {
            return Err("The new level must lie inside the storey above the chosen level".into());
        }
        storeys.insert(level, Storey::new(names[0].trim(), z, heights[0]));
        let mut new_levels = levels.clone();
        new_levels.insert(level + 1, z);
        model.set_storeys(storeys_on(&new_levels, &storeys));
        ensure_level_lines(model);
        // Frames crossing the new level are divided there (ETABS breaks
        // objects at story levels): columns and braces now end on it.
        return Ok(split_frames_at_level(model, z));
    }
    if let Some(c) = copy_from {
        if c >= storeys.len() {
            return Err("No such storey to copy".into());
        }
    }
    let dh: f64 = heights.iter().sum();
    // Joints on the level used by objects reaching above it move up with
    // them, or are split from the floor when something else uses them too.
    let z = |m: &Model, j: JointId| m.joints[j].position[2];
    let above = |m: &Model, js: &[JointId]| js.iter().any(|&j| z(m, j) > at + tol);
    let up_frames: Vec<FrameId> = model.frames.iter().filter(|(_, f)| above(model, &[f.joint_i, f.joint_j])).map(|(id, _)| id).collect();
    let up_areas: Vec<AreaId> = model.areas.iter().filter(|(_, a)| above(model, &a.joints)).map(|(id, _)| id).collect();
    let up_load_areas: Vec<LoadAreaId> =
        model.load_areas.iter().filter(|(_, a)| above(model, &a.joints)).map(|(id, _)| id).collect();
    let up_openings: Vec<OpeningId> = model.openings.iter().filter(|(_, o)| above(model, &o.joints)).map(|(id, _)| id).collect();
    let on_level = |m: &Model, j: JointId| (z(m, j) - at).abs() <= tol;
    let mut users_below: BTreeSet<JointId> = BTreeSet::new();
    let mut users_above: BTreeSet<JointId> = BTreeSet::new();
    for (id, f) in model.frames.iter() {
        let set = if up_frames.contains(&id) { &mut users_above } else { &mut users_below };
        set.extend([f.joint_i, f.joint_j]);
    }
    for (id, a) in model.areas.iter() {
        let set = if up_areas.contains(&id) { &mut users_above } else { &mut users_below };
        set.extend(a.joints.iter().copied());
    }
    for (id, a) in model.load_areas.iter() {
        let set = if up_load_areas.contains(&id) { &mut users_above } else { &mut users_below };
        set.extend(a.joints.iter().copied());
    }
    for (id, o) in model.openings.iter() {
        let set = if up_openings.contains(&id) { &mut users_above } else { &mut users_below };
        set.extend(o.joints.iter().copied());
    }
    let mut moved: BTreeSet<JointId> = model.joints.iter().filter(|(_, j)| j.position[2] > at + tol).map(|(id, _)| id).collect();
    let mut split: BTreeMap<JointId, JointId> = BTreeMap::new();
    for j in users_above.iter().copied().filter(|&j| on_level(model, j)).collect::<Vec<_>>() {
        let joint = &model.joints[j];
        let keep = users_below.contains(&j) || joint.is_supported() || joint.spring.iter().any(|&k| k != 0.0);
        if keep {
            let p = joint.position;
            let axes = joint.local_axes;
            let nj = model.add_joint([p[0], p[1], p[2] + dh]);
            model.joints[nj].local_axes = axes;
            split.insert(j, nj);
        } else {
            moved.insert(j);
        }
    }
    for id in up_frames {
        let f = &mut model.frames[id];
        if let Some(&n) = split.get(&f.joint_i) {
            f.joint_i = n;
        }
        if let Some(&n) = split.get(&f.joint_j) {
            f.joint_j = n;
        }
    }
    for id in up_areas {
        let a = &mut model.areas[id];
        for j in a.joints.iter_mut() {
            if let Some(&n) = split.get(j) {
                *j = n;
            }
        }
        a.remap_edge_joints(&split);
    }
    for id in up_load_areas {
        let a = &mut model.load_areas[id];
        for j in a.joints.iter_mut() {
            if let Some(&n) = split.get(j) {
                *j = n;
            }
        }
    }
    for id in up_openings {
        let o = &mut model.openings[id];
        for j in o.joints.iter_mut() {
            if let Some(&n) = split.get(j) {
                *j = n;
            }
        }
    }
    for j in moved {
        model.joints[j].position[2] += dh;
    }
    let step = |v: f64| if v > at + tol { v + dh } else { v };
    map_elevations(model, &step, false);
    // Storeys: the new ones on the level, the ones above moved up.
    let mut new_levels: Vec<f64> = levels[..=level].to_vec();
    let mut zc = at;
    for h in heights {
        zc += h;
        new_levels.push(zc);
    }
    new_levels.extend(levels[level + 1..].iter().map(|l| l + dh));
    let mut all = storeys.clone();
    for (k, n) in names.iter().enumerate() {
        all.insert(level + k, Storey::new(n.trim(), 0.0, 1.0));
    }
    model.set_storeys(storeys_on(&new_levels, &all));
    ensure_level_lines(model);
    // Copies of the source storey into the new ones.
    let mut out = Selection::default();
    if let Some(c) = copy_from {
        // Index of the source storey after the insertion.
        let src = if c < level { c } else { c + heights.len() };
        let targets: Vec<usize> = (level..level + heights.len()).collect();
        out = copy_storey(model, src, &targets, &ReplicateOptions { copy_joint_assignments: false, copy_loads: true, copy_groups: false, copy_load_areas: true })?;
    }
    Ok(out)
}

/// Deletes storey `k` (index from the bottom). With `keep_objects` only the
/// level goes: the storey above reaches down to the floor below (ETABS
/// "keep existing structure"). Otherwise the storey's frames and areas (its
/// floor and the columns below) are deleted, everything above moves down by
/// its height and the joints that meet on the floor below are merged
/// (supports kept).
pub fn delete_storey(model: &mut Model, k: usize, keep_objects: bool) -> Result<(), String> {
    let levels = model.floor_levels();
    let storeys: Vec<Storey> = model.storeys_bottom_up().into_iter().map(|(_, s)| s.clone()).collect();
    if k >= storeys.len() {
        return Err("No such storey".into());
    }
    let mut rest = storeys.clone();
    let gone = rest.remove(k);
    for s in rest.iter_mut() {
        if s.similar_to.as_deref() == Some(gone.name.as_str()) {
            s.similar_to = None;
        }
    }
    let (bottom, top) = (levels[k], levels[k + 1]);
    if keep_objects {
        let mut new_levels = levels.clone();
        new_levels.remove(k + 1);
        if rest.is_empty() {
            model.set_storeys(Vec::new());
        } else {
            model.set_storeys(storeys_on(&new_levels, &rest));
        }
        return Ok(());
    }
    let tol = level_tol(model);
    let sel = storey_selection(model, bottom, top);
    model.delete_frames(&sel.frames);
    model.delete_areas(&sel.areas);
    let in_storey = |z: f64| z > bottom + tol && z <= top + tol;
    let floor_loads: BTreeSet<LoadAreaId> = model
        .load_areas
        .iter()
        .filter(|(_, a)| a.joints.iter().all(|&j| in_storey(model.joints[j].position[2])))
        .map(|(id, _)| id)
        .collect();
    model.delete_load_areas(&floor_loads);
    let floor_openings: BTreeSet<OpeningId> = model
        .openings
        .iter()
        .filter(|(_, o)| o.joints.iter().all(|&j| in_storey(model.joints[j].position[2])))
        .map(|(id, _)| id)
        .collect();
    model.delete_openings(&floor_openings);
    let used: BTreeSet<JointId> = model
        .frames
        .values()
        .flat_map(|f| [f.joint_i, f.joint_j])
        .chain(model.areas.values().flat_map(|a| a.joints.iter().copied()))
        .chain(model.load_areas.values().flat_map(|a| a.joints.iter().copied()))
        .chain(model.openings.values().flat_map(|o| o.joints.iter().copied()))
        .collect();
    let orphans: BTreeSet<JointId> =
        model.joints.iter().filter(|(id, j)| in_storey(j.position[2]) && !used.contains(id)).map(|(id, _)| id).collect();
    model.delete_joints(&orphans);
    let h = top - bottom;
    let mut new_levels = levels.clone();
    for l in new_levels.iter_mut().skip(k + 1) {
        *l -= h;
    }
    let map = LevelMap { old: levels.clone(), new: new_levels.clone(), inner: InnerJoints::Proportional, tol };
    map_elevations(model, &|z| map.map(z), true);
    let on_floor: BTreeSet<JointId> = model.joints.iter().filter(|(_, j)| (j.position[2] - bottom).abs() <= tol).map(|(id, _)| id).collect();
    merge_joints_in(model, tol, Some(&on_floor));
    new_levels.remove(k + 1);
    if rest.is_empty() {
        model.set_storeys(Vec::new());
    } else {
        model.set_storeys(storeys_on(&new_levels, &rest));
    }
    ensure_level_lines(model);
    Ok(())
}

/// Copies the frames, areas and floor load areas of storey `from` (with
/// their loads, and the joint loads of its joints: [`storey_selection`])
/// into each storey of `to` (indices from the bottom), stretched to the
/// target storey's height (RFEM copies "including loading", ETABS's story
/// replication copies the assignments). Copies meet the existing joints of
/// the target floors; members and load areas that exist already are skipped
/// (and joint loads on joints that exist already are not copied, so nothing
/// is doubled). The generated frame loads of copied load areas are made by
/// the caller (`keystone_loads::area_to_frame::update`). Joints of the copied floor get
/// the target storey's diaphragm when the source floor's joints had the
/// source storey's diaphragm. Returns the new objects.
pub fn copy_storey(model: &mut Model, from: usize, to: &[usize], opts: &ReplicateOptions) -> Result<Selection, String> {
    let levels = model.floor_levels();
    let storeys: Vec<Storey> = model.storeys_bottom_up().into_iter().map(|(_, s)| s.clone()).collect();
    if from >= storeys.len() || to.iter().any(|&t| t >= storeys.len()) {
        return Err("No such storey".into());
    }
    let src = (levels[from], levels[from + 1]);
    let sel = storey_selection(model, src.0, src.1);
    let tol = level_tol(model);
    let had_diaphragm = storeys[from].diaphragm.is_some_and(|d| {
        sel.all_joints(model).iter().any(|&j| (model.joints[j].position[2] - src.1).abs() <= tol && model.joints[j].diaphragm == Some(d))
    });
    let mut out = Selection::default();
    for &t in to.iter().filter(|&&t| t != from) {
        let dst = (levels[t], levels[t + 1]);
        let before: BTreeSet<JointId> = model.joints.ids().collect();
        let new = replicate(model, &sel, &[Xform::storey(src, dst)], opts);
        if let (true, Some(d)) = (had_diaphragm, storeys[t].diaphragm.filter(|&d| model.diaphragms.contains(d))) {
            let fresh: Vec<JointId> =
                new.all_joints(model).into_iter().filter(|j| !before.contains(j) && (model.joints[*j].position[2] - dst.1).abs() <= tol).collect();
            for j in fresh {
                model.joints[j].diaphragm = Some(d);
            }
        }
        out.frames.extend(new.frames);
        out.areas.extend(new.areas);
        out.joints.extend(new.joints.iter().copied().filter(|j| !before.contains(j)));
        out.load_areas.extend(new.load_areas);
        if opts.copy_loads {
            out.joints.extend(copy_joint_loads_to_existing(model, &sel.joints, &Xform::storey(src, dst), &before));
        }
    }
    Ok(out)
}

/// The joint loads and imposed displacements of `joints` copied onto the
/// joints at their transformed positions that existed before the copy
/// (`before`), in each pattern the target joint has none of (so copying a
/// storey twice doubles nothing). Replication itself loads only new joints;
/// a storey copy usually lands on floors whose joints exist. Returns the
/// joints that received loads.
fn copy_joint_loads_to_existing(model: &mut Model, joints: &BTreeSet<JointId>, xf: &Xform, before: &BTreeSet<JointId>) -> BTreeSet<JointId> {
    let tol = model.merge_tolerance();
    let mut out = BTreeSet::new();
    for &j in joints {
        let Some(src) = model.joints.get(j) else { continue };
        let Some(target) = model.joint_at(xf.point(src.position), tol).filter(|t| before.contains(t) && *t != j) else { continue };
        let loads: Vec<JointLoad> = model.joint_loads.iter().filter(|l| l.joint == j && l.generated.is_none()).cloned().collect();
        for l in loads {
            if model.joint_loads.iter().any(|x| x.joint == target && x.pattern == l.pattern && x.generated.is_none()) {
                continue;
            }
            let axes = model.load_axes(l.system.as_deref()).map(|s| s.axes);
            let values = if l.local { l.values } else { xf.in_system(axes.as_ref()).joint_values(l.values) };
            model.joint_loads.push(JointLoad { local: l.local, system: l.system.clone(), ..JointLoad::new(l.pattern, target, values) });
            out.insert(target);
        }
        let disps: Vec<JointDisplacement> = model.joint_displacements.iter().filter(|l| l.joint == j).cloned().collect();
        for l in disps {
            if model.joint_displacements.iter().any(|x| x.joint == target && x.pattern == l.pattern) {
                continue;
            }
            model.joint_displacements.push(JointDisplacement { pattern: l.pattern, joint: target, values: xf.joint_values(l.values) });
            out.insert(target);
        }
    }
    out
}

/// Which storeys a drawing command also draws on (ETABS "one / similar / all stories").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FloorScope {
    /// Only where it was drawn.
    #[default]
    One,
    /// Also on the master and the storeys similar to it ([`similar_group`]).
    Similar,
    /// On every storey (never on the base level).
    All,
}

impl FloorScope {
    pub const ALL: [FloorScope; 3] = [Self::One, Self::Similar, Self::All];

    pub fn label(self) -> &'static str {
        match self {
            Self::One => "This floor only",
            Self::Similar => "Similar floors",
            Self::All => "All floors",
        }
    }
}

/// The storey (index from the bottom) the points belong to: all of them
/// between its bottom and top, not all on its bottom.
pub fn storey_of_points(levels: &[f64], zs: &[f64], tol: f64) -> Option<usize> {
    let lo = zs.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = zs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    (0..levels.len().saturating_sub(1)).find(|&k| lo >= levels[k] - tol && hi <= levels[k + 1] + tol && hi > levels[k] + tol)
}

/// Copies newly drawn objects (`sel`: frames, areas and joints) to the
/// storeys `scope` asks for: each object goes from the storey it lies in
/// to the others of its scope, stretched to their heights (joints keep
/// their assignments, loads are copied). Objects outside the storeys (on
/// the base, above the top) are not copied. Returns the copies.
pub fn copy_to_floors(model: &mut Model, sel: &Selection, scope: FloorScope) -> Selection {
    let mut out = Selection::default();
    if scope == FloorScope::One || model.storeys.is_empty() {
        return out;
    }
    let levels = model.floor_levels();
    let storeys: Vec<Storey> = model.storeys_bottom_up().into_iter().map(|(_, s)| s.clone()).collect();
    let tol = level_tol(model);
    let z = |m: &Model, j: JointId| m.joints.get(j).map(|j| j.position[2]);
    // Objects grouped by their storey.
    let mut groups: BTreeMap<usize, Selection> = BTreeMap::new();
    for &f in &sel.frames {
        let Some(fr) = model.frames.get(f) else { continue };
        let zs: Vec<f64> = [fr.joint_i, fr.joint_j].iter().filter_map(|&j| z(model, j)).collect();
        if let Some(k) = storey_of_points(&levels, &zs, tol) {
            groups.entry(k).or_default().frames.insert(f);
        }
    }
    for &a in &sel.areas {
        let Some(ar) = model.areas.get(a) else { continue };
        let zs: Vec<f64> = ar.joints.iter().filter_map(|&j| z(model, j)).collect();
        if let Some(k) = storey_of_points(&levels, &zs, tol) {
            groups.entry(k).or_default().areas.insert(a);
        }
    }
    for &j in &sel.joints {
        let Some(zj) = z(model, j) else { continue };
        if let Some(k) = storey_of_points(&levels, &[zj], tol) {
            groups.entry(k).or_default().joints.insert(j);
        }
    }
    for &a in &sel.load_areas {
        let Some(la) = model.load_areas.get(a) else { continue };
        let zs: Vec<f64> = la.joints.iter().filter_map(|&j| z(model, j)).collect();
        if let Some(k) = storey_of_points(&levels, &zs, tol) {
            groups.entry(k).or_default().load_areas.insert(a);
        }
    }
    let opts = ReplicateOptions::default();
    for (k, g) in groups {
        let targets: Vec<usize> = match scope {
            FloorScope::One => Vec::new(),
            FloorScope::Similar => similar_group(&storeys, k),
            FloorScope::All => (0..storeys.len()).filter(|&t| t != k).collect(),
        };
        let src = (levels[k], levels[k + 1]);
        for t in targets {
            let new = replicate(model, &g, &[Xform::storey(src, (levels[t], levels[t + 1]))], &opts);
            out.frames.extend(new.frames);
            out.areas.extend(new.areas);
            out.joints.extend(new.joints);
            out.load_areas.extend(new.load_areas);
        }
    }
    out
}

#[cfg(test)]
#[path = "floors_tests.rs"]
mod floors_tests;
