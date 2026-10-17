//! Storeys and section cuts in the session: their commands (each one undo
//! step that keeps the analysis results, which do not depend on them), the
//! floor commands that move the model with its levels (storey heights and
//! elevations, insert, delete and copy storeys, drawing on similar floors;
//! these change the analysis) and their results (section cut forces and
//! storey results of the current analysis results).

use crate::commands::{CommandError, CommandResult};
use crate::Session;
use keystone_core::edit::{self, FloorScope, InnerJoints, InsertMode, ReplicateOptions};
use keystone_core::model::storeys::{self, GeneratedStoreys, StoreySource};
use keystone_core::{AreaId, FrameId, JointId, Named, SectionCut, SectionCutId, Storey};
use keystone_solver::post::{CutResult, StoreyResults};

/// The last joint, frame and area ids at some moment (see [`Session::object_mark`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ObjectMark {
    pub joint: Option<JointId>,
    pub frame: Option<FrameId>,
    pub area: Option<AreaId>,
    pub load_area: Option<keystone_core::LoadAreaId>,
}

/// Unique non-empty names, positive heights, valid masters.
fn check_storeys(list: &[Storey]) -> Result<(), CommandError> {
    let mut names = std::collections::BTreeSet::new();
    for s in list {
        let name = s.name.trim();
        if name.is_empty() {
            return Err(CommandError("Every storey needs a name".into()));
        }
        if !names.insert(name.to_string()) {
            return Err(CommandError(format!("Two storeys are named {name}")));
        }
        if !(s.height > 0.0) || !s.elevation.is_finite() {
            return Err(CommandError(format!("Storey {name}: the height must be positive")));
        }
    }
    storeys::check_similar(list).map_err(CommandError)
}

impl Session {
    // ---- storeys -----------------------------------------------------------------------

    /// Storeys of the model from `source` above `base` (the lowest supported
    /// joint when `None`), without changing the model (a preview).
    pub fn preview_storeys(&self, source: &StoreySource, base: Option<f64>) -> Result<GeneratedStoreys, CommandError> {
        storeys::generate(&self.model, source, base).map_err(CommandError)
    }

    /// Replaces the model's storeys by `list` (sorted by elevation) without
    /// moving anything but adding a Z grid line at each new level. Names
    /// must be unique, heights positive and "similar to" names valid.
    pub fn set_storeys(&mut self, mut list: Vec<Storey>) -> CommandResult {
        list.sort_by(|a, b| a.elevation.total_cmp(&b.elevation));
        check_storeys(&list)?;
        let description = match list.len() {
            0 => "Deleted the storeys".to_string(),
            n => format!("Set {n} storey(s)"),
        };
        Ok(self.edit_keeping_results(&description, |m| {
            if m.storeys_bottom_up().into_iter().map(|(_, s)| s.clone()).collect::<Vec<_>>() != list {
                m.set_storeys(list);
                edit::ensure_level_lines(m);
            }
        }))
    }

    // ---- floors ------------------------------------------------------------------------

    /// Applies an edited floor table: `rows` are the storeys from the bottom
    /// up (names, elevations, diaphragms, masters; heights follow from the
    /// elevations and `base`). With the same number of storeys as the model
    /// the levels move to the new elevations and, with `move_model`, the
    /// model moves with them (one undo step); otherwise the storeys are
    /// replaced as [`Session::set_storeys`] does.
    pub fn apply_floor_table(&mut self, rows: Vec<Storey>, base: f64, inner: InnerJoints, move_model: bool) -> CommandResult {
        let mut rows = rows;
        let mut below = base;
        for r in rows.iter_mut() {
            r.name = r.name.trim().to_string();
            r.height = r.elevation - below;
            below = r.elevation;
        }
        check_storeys(&rows)?;
        let old = self.model.floor_levels();
        if old.len() != rows.len() + 1 {
            return self.set_storeys(rows);
        }
        let levels: Vec<f64> = std::iter::once(base).chain(rows.iter().map(|r| r.elevation)).collect();
        let moved = old.iter().zip(&levels).any(|(a, b)| a != b);
        let description = if moved && move_model { "Changed the floor levels (model moved)" } else { "Changed the floors" };
        let mut test = self.model.clone();
        if moved {
            edit::move_floor_levels(&mut test, &levels, inner, move_model).map_err(CommandError)?;
        }
        let renames: Vec<(String, String)> =
            self.model.storeys_bottom_up().into_iter().zip(&rows).map(|((_, s), r)| (s.name.clone(), r.name.clone())).collect();
        if test.storeys_bottom_up().into_iter().map(|(_, s)| s.clone()).collect::<Vec<_>>() != rows {
            test.set_storeys(rows);
        }
        // Grid storey ranges and Z labels that name a renamed storey follow it.
        test.follow_storey_renames(&renames);
        edit::ensure_level_lines(&mut test);
        Ok(self.edit_keeping_results(description, |m| *m = test))
    }

    /// Labels the Z grid line of every floor level with its storey's name
    /// (they then move with the levels and follow renamed storeys). One undo
    /// step that keeps the results.
    pub fn label_level_lines(&mut self) -> CommandResult {
        if self.model.storeys.is_empty() {
            return Err(CommandError("The model has no storeys".into()));
        }
        let mut test = self.model.clone();
        if test.label_level_lines_with_storeys() == 0 {
            return Ok(None);
        }
        Ok(self.edit_keeping_results("Labelled the Z grid lines with the storey names", |m| *m = test))
    }

    /// Inserts storeys above floor level `level` (0 = the base); see
    /// [`keystone_core::edit::insert_storeys`]. One undo step.
    pub fn insert_floors(&mut self, level: usize, heights: &[f64], names: &[String], mode: InsertMode, copy_from: Option<usize>) -> CommandResult {
        let mut test = self.model.clone();
        // Walls the new level crosses (keeping the elevations) are not divided: say so.
        let walls = match (mode, self.model.floor_levels().get(level)) {
            (InsertMode::KeepElevations, Some(&at)) => edit::areas_crossing_level(&self.model, at + heights.first().copied().unwrap_or(0.0)).len(),
            _ => 0,
        };
        let new = edit::insert_storeys(&mut test, level, heights, names, mode, copy_from).map_err(CommandError)?;
        if !new.load_areas.is_empty() || mode == InsertMode::KeepElevations {
            // Copied load areas and divided columns: their floor loads again.
            keystone_loads::area_to_frame::update(&mut test);
        }
        let mut what = match names {
            [one] => format!("Inserted storey {}", one.trim()),
            _ => format!("Inserted {} storeys", names.len()),
        };
        if mode == InsertMode::KeepElevations && !new.frames.is_empty() {
            what.push_str(&format!(" ({} frame(s) divided at the new level)", new.frames.len()));
        }
        if walls > 0 {
            what.push_str(&format!("; {walls} wall(s) cross the new level and were not divided"));
        }
        Ok(self.edit_keeping_results(&what, |m| *m = test))
    }

    /// Deletes storey `k` (from the bottom), with its objects (everything
    /// above moves down) or keeping them (only the level goes). One undo step.
    pub fn delete_floor(&mut self, k: usize, keep_objects: bool) -> CommandResult {
        let name = self.model.storeys_bottom_up().get(k).map(|(_, s)| s.name.clone()).ok_or_else(|| CommandError("No such storey".into()))?;
        let mut test = self.model.clone();
        edit::delete_storey(&mut test, k, keep_objects).map_err(CommandError)?;
        let what = if keep_objects { format!("Removed level {name}") } else { format!("Deleted storey {name} and its objects") };
        Ok(self.edit_keeping_results(&what, |m| *m = test))
    }

    /// Copies the frames and areas of storey `from` into the storeys `to`
    /// (indices from the bottom), with their loads. One undo step.
    pub fn copy_floor(&mut self, from: usize, to: &[usize]) -> CommandResult {
        let name = self.model.storeys_bottom_up().get(from).map(|(_, s)| s.name.clone()).ok_or_else(|| CommandError("No such storey".into()))?;
        let targets: Vec<usize> = to.iter().copied().filter(|&t| t != from).collect();
        if targets.is_empty() {
            return Err(CommandError("Choose the storeys to copy to".into()));
        }
        let mut test = self.model.clone();
        let new = edit::copy_storey(&mut test, from, &targets, &ReplicateOptions { copy_joint_assignments: false, copy_loads: true, copy_groups: false, copy_load_areas: true }).map_err(CommandError)?;
        if !new.load_areas.is_empty() {
            keystone_loads::area_to_frame::update(&mut test);
        }
        if new.is_empty() {
            return Err(CommandError(format!("Nothing to copy: storey {name} has no frames or areas that the chosen storeys lack")));
        }
        Ok(self.edit(&format!("Copied storey {name} to {} storey(s)", targets.len()), |m| *m = test))
    }

    /// The last object ids, to find what a drawing command creates ([`Session::objects_since`]).
    pub fn object_mark(&self) -> ObjectMark {
        ObjectMark {
            joint: self.model.joints.ids().next_back(),
            frame: self.model.frames.ids().next_back(),
            area: self.model.areas.ids().next_back(),
            load_area: self.model.load_areas.ids().next_back(),
        }
    }

    /// Every joint, frame, area and floor load area created since `mark`
    /// (joints made as the ends of new frames included).
    pub fn objects_created_since(&self, mark: &ObjectMark) -> keystone_core::groups::ObjectSet {
        fn after<I: keystone_core::EntityId + Ord + Copy, T>(arena: &keystone_core::Arena<I, T>, mark: Option<I>) -> std::collections::BTreeSet<I> {
            arena.ids().rev().take_while(|&id| mark.is_none_or(|k| id > k)).collect()
        }
        let m = &self.model;
        keystone_core::groups::ObjectSet {
            joints: after(&m.joints, mark.joint),
            frames: after(&m.frames, mark.frame),
            areas: after(&m.areas, mark.area),
            load_areas: after(&m.load_areas, mark.load_area),
            member_sets: Default::default(),
            openings: Default::default(),
        }
    }

    /// Frames and areas created since `mark`, and the joints created since
    /// then that none of them uses (drawn joints).
    pub fn objects_since(&self, mark: &ObjectMark) -> edit::Selection {
        let m = &self.model;
        let mut sel = edit::Selection {
            frames: m.frames.ids().rev().take_while(|&id| mark.frame.is_none_or(|k| id > k)).collect(),
            areas: m.areas.ids().rev().take_while(|&id| mark.area.is_none_or(|k| id > k)).collect(),
            joints: Default::default(),
            load_areas: Default::default(),
            openings: Default::default(),
        };
        let used = sel.all_joints(m);
        sel.joints = m.joints.ids().rev().take_while(|&id| mark.joint.is_none_or(|k| id > k)).filter(|j| !used.contains(j)).collect();
        sel
    }

    /// Copies the objects drawn since `mark` to the floors of `scope` (the
    /// similar storeys or all storeys), as part of the drawing's undo step.
    pub fn copy_drawn_to_floors(&mut self, mark: &ObjectMark, scope: FloorScope) -> Option<crate::Changed> {
        if scope == FloorScope::One || self.model.storeys.is_empty() {
            return None;
        }
        let sel = self.objects_since(mark);
        if sel.is_empty() {
            return None;
        }
        let info = self.history();
        let description = match info.descriptions.get(info.current) {
            Some(d) => format!("{d} ({})", scope.label().to_lowercase()),
            None => scope.label().to_string(),
        };
        self.amend_last(&description, |m| {
            edit::copy_to_floors(m, &sel, scope);
        })
    }


    /// Generates the storeys from `source` (replacing the old ones).
    pub fn generate_storeys(&mut self, source: &StoreySource, base: Option<f64>) -> Result<(Option<crate::Changed>, GeneratedStoreys), CommandError> {
        let g = self.preview_storeys(source, base)?;
        let changed = self.set_storeys(g.storeys.clone())?;
        Ok((changed, g))
    }

    // ---- section cuts ------------------------------------------------------------------

    /// First unused section cut name "SC1", "SC2", ….
    pub fn next_section_cut_name(&self) -> String {
        (1..).map(|n| format!("SC{n}")).find(|c| self.model.section_cuts.find(c).is_none()).unwrap()
    }

    fn check_cut(&self, cut: &SectionCut, own: Option<SectionCutId>) -> Result<(), CommandError> {
        let name = cut.name.trim();
        if name.is_empty() {
            return Err(CommandError("The section cut needs a name".into()));
        }
        if self.model.section_cuts.iter().any(|(id, c)| c.name() == name && Some(id) != own) {
            return Err(CommandError(format!("A section cut named {name} exists already")));
        }
        if let keystone_core::CutDefinition::Plane { normal, .. } = &cut.definition {
            if !normal.iter().any(|v| *v != 0.0) || normal.iter().any(|v| !v.is_finite()) {
                return Err(CommandError("The cut plane needs a normal direction".into()));
            }
        }
        Ok(())
    }

    /// Chooses what the storey stiffness divides the storey shear by (one
    /// undo step; the analysis results stay).
    pub fn set_storey_stiffness(&mut self, basis: keystone_core::StoreyStiffnessBasis) -> CommandResult {
        Ok(self.edit_keeping_results(&format!("Storey stiffness from: {}", basis.label().to_lowercase()), |m| m.storey_stiffness = basis))
    }

    /// Adds a section cut.
    pub fn add_section_cut(&mut self, cut: SectionCut) -> CommandResult {
        self.check_cut(&cut, None)?;
        let name = cut.name.trim().to_string();
        Ok(self.edit_keeping_results(&format!("Added section cut {name}"), |m| {
            let mut cut = cut;
            cut.name = name.clone();
            m.section_cuts.insert(cut);
        }))
    }

    /// Changes section cut `id`.
    pub fn change_section_cut(&mut self, id: SectionCutId, cut: SectionCut) -> CommandResult {
        if !self.model.section_cuts.contains(id) {
            return Err(CommandError("The section cut no longer exists".into()));
        }
        self.check_cut(&cut, Some(id))?;
        let name = cut.name.trim().to_string();
        Ok(self.edit_keeping_results(&format!("Changed section cut {name}"), |m| {
            let mut cut = cut;
            cut.name = name.clone();
            m.section_cuts[id] = cut;
        }))
    }

    /// Deletes section cuts.
    pub fn delete_section_cuts(&mut self, ids: &[SectionCutId]) -> CommandResult {
        let names: Vec<String> = ids.iter().filter_map(|&id| self.model.section_cuts.get(id)).map(|c| c.name.clone()).collect();
        if names.is_empty() {
            return Ok(None);
        }
        Ok(self.edit_keeping_results(&format!("Deleted section cut(s) {}", names.join(", ")), |m| {
            for &id in ids {
                m.section_cuts.remove(id);
            }
        }))
    }

    // ---- results -----------------------------------------------------------------------

    /// Forces of every section cut for every static case and combination of
    /// the current results (`None` without results).
    pub fn section_cut_results(&self) -> Option<Vec<CutResult>> {
        let results = self.results.as_ref()?;
        Some(keystone_solver::post::section_cut_results(&self.model, results))
    }

    /// Storey results of the current results (`None` without results or
    /// storeys). Centres of rigidity come from unit loads on the analysed
    /// model's stiffness (one more factorisation, and one per storey without
    /// a rigid diaphragm).
    pub fn storey_results(&self) -> Option<StoreyResults> {
        let results = self.results.as_ref()?;
        if self.model.storeys.is_empty() {
            return None;
        }
        let mut out = match keystone_solver::storey_centres_of_rigidity(&self.model) {
            Ok(r) => keystone_solver::post::storey_results(&self.model, results, Some(&r)),
            Err(e) => {
                let mut s = keystone_solver::post::storey_results(&self.model, results, None);
                s.notes.push(format!("Centres of rigidity: {e}"));
                s
            }
        };
        if out.storeys.iter().any(|s| s.rigidity_basis == Some(keystone_solver::RigidityBasis::FloorMadeRigid)) {
            out.notes.push(
                "Storeys without a rigid diaphragm: the centre of rigidity is found with the floor made rigid for this calculation only (the analysis keeps the flexible floor).".into(),
            );
        }
        Some(out)
    }
}
