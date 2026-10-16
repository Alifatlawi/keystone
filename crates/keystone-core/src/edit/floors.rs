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
/// reference points.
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
    }
    let mut z: Vec<f64> = model.grid.z.iter().map(|&v| f(v)).collect();
    z.sort_by(|a, b| a.total_cmp(b));
    z.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    if z != model.grid.z {
        model.grid.z = z;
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
    let mut z: Vec<f64> = model.grid.z.iter().map(|&v| f(v)).collect();
    z.sort_by(|a, b| a.total_cmp(b));
    z.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    model.grid.z = z;
}

/// The frames and areas of storey `k` lying between `bottom` and `top`: all
/// their joints in that range, not all on the floor below (the floor at the
/// top and the columns, walls and braces below it).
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
    Selection {
        joints: BTreeSet::new(),
        frames: model.frames.iter().filter(|(_, f)| belongs(&mut [z(f.joint_i), z(f.joint_j)].into_iter())).map(|(id, _)| id).collect(),
        areas: model.areas.iter().filter(|(_, a)| belongs(&mut a.joints.iter().map(|&j| z(j)))).map(|(id, _)| id).collect(),
    }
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
/// it (which gets shorter); nothing moves and nothing is copied.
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
        return Ok(Selection::default());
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
        out = copy_storey(model, src, &targets, &ReplicateOptions { copy_joint_assignments: false, copy_loads: true, copy_groups: false })?;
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

/// Copies the frames and areas of storey `from` (with their loads) into
/// each storey of `to` (indices from the bottom), stretched to the target
/// storey's height. Copies meet the existing joints of the target floors;
/// members that exist already are skipped. Joints of the copied floor get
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
        out.joints.extend(new.joints);
    }
    Ok(out)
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
        }
    }
    out
}

#[cfg(test)]
#[path = "floors_tests.rs"]
mod floors_tests;
