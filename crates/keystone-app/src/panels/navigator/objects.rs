//! What tree entries stand for, and showing, hiding, zooming to and deleting them.

use super::*;

/// The joints, frames and areas an entry stands for (what "Show only these",
/// "Hide" and "Zoom to" act on). Properties stand for the objects using them.
pub fn objects(m: &Model, entry: Entry) -> Selection {
    let mut s = Selection::default();
    match entry {
        Entry::Node(Node::Category(Category::Structure)) => {
            s.joints = m.joints.ids().collect();
            s.frames = m.frames.ids().collect();
            s.areas = m.areas.ids().collect();
        }
        Entry::Node(Node::Category(_)) => {}
        Entry::Node(Node::Class(c)) => match c {
            Class::Joints => s.joints = m.joints.ids().collect(),
            Class::Frames => s.frames = m.frames.ids().collect(),
            Class::Areas => s.areas = m.areas.ids().collect(),
            Class::Openings => s.openings = m.openings.ids().collect(),
            Class::MemberSets => s.frames = m.member_set_index().into_keys().collect(),
            Class::Supports => s.joints = m.joints.iter().filter(|(_, j)| support_key(j).is_some()).map(|(id, _)| id).collect(),
            Class::Releases => s.frames = m.frames.iter().filter(|(_, f)| release_key(f) != 0).map(|(id, _)| id).collect(),
            Class::Loads => {
                for p in m.patterns.ids() {
                    let o = objects(m, Entry::Item(Item::Pattern(p)));
                    s.joints.extend(o.joints);
                    s.frames.extend(o.frames);
                    s.areas.extend(o.areas);
                }
            }
            Class::SteelDesign | Class::ConcreteDesign => {
                let kind = if c == Class::SteelDesign { MaterialKind::Steel } else { MaterialKind::Concrete };
                s.frames = m
                    .frames
                    .iter()
                    .filter(|(_, f)| m.sections.get(f.section).and_then(|x| m.materials.get(x.material)).is_some_and(|x| x.kind == kind))
                    .map(|(id, _)| id)
                    .collect();
            }
            _ => {}
        },
        Entry::Node(Node::SupportsOf(k)) => s.joints = m.joints.iter().filter(|(_, j)| support_key(j) == Some(k)).map(|(id, _)| id).collect(),
        Entry::Node(Node::ReleasesOf(k)) => s.frames = m.frames.iter().filter(|(_, f)| release_key(f) == k).map(|(id, _)| id).collect(),
        Entry::Node(Node::LoadsOf(p)) => return objects(m, Entry::Item(Item::Pattern(p))),
        Entry::Node(Node::Level(k)) => s.joints = m.joints.iter().filter(|(_, j)| level_key(j.position[2]) == k).map(|(id, _)| id).collect(),
        Entry::Node(Node::FramesOf(sec)) | Entry::Item(Item::Section(sec)) => {
            s.frames = m.frames.iter().filter(|(_, f)| f.section == sec).map(|(id, _)| id).collect()
        }
        Entry::Node(Node::AreasOf(sec)) | Entry::Item(Item::ShellSection(sec)) => {
            s.areas = m.areas.iter().filter(|(_, a)| a.section == sec).map(|(id, _)| id).collect()
        }
        Entry::Item(item) => match item {
            Item::Joint(id) => {
                s.joints.insert(id);
            }
            Item::Frame(id) => {
                s.frames.insert(id);
            }
            Item::Area(id) => {
                s.areas.insert(id);
            }
            Item::Opening(id) => {
                s.openings.insert(id);
            }
            Item::Material(mat) => {
                s.frames = m.frames.iter().filter(|(_, f)| m.sections.get(f.section).is_some_and(|x| x.material == mat)).map(|(id, _)| id).collect();
                s.areas = m.areas.iter().filter(|(_, a)| m.shell_sections.get(a.section).is_some_and(|x| x.material == mat)).map(|(id, _)| id).collect();
            }
            Item::SupportType(t) => s.joints = m.support_type_usage().remove(&t).unwrap_or_default().into_iter().collect(),
            Item::ReleaseType(t) => s.frames = m.release_type_usage().remove(&t).unwrap_or_default().into_iter().collect(),
            Item::Diaphragm(d) => s.joints = m.joints.iter().filter(|(_, j)| j.diaphragm == Some(d)).map(|(id, _)| id).collect(),
            Item::Constraint(c) => s.joints = m.joints.iter().filter(|(_, j)| j.constraints.contains(&c)).map(|(id, _)| id).collect(),
            Item::Pattern(p) => {
                s.joints = m.joint_loads.iter().filter(|l| l.pattern == p).map(|l| l.joint).collect();
                s.joints.extend(m.joint_displacements.iter().filter(|l| l.pattern == p).map(|l| l.joint));
                s.frames = m.frame_loads.iter().filter(|l| l.pattern == p).map(|l| l.frame).collect();
                s.areas = m.area_loads.iter().filter(|l| l.pattern == p).map(|l| l.area).collect();
            }
            Item::MemberSet(id) => {
                if let Some(set) = m.member_sets.get(id) {
                    s.frames = set.frames.iter().copied().collect();
                }
            }
            Item::Group(id) => from_objects(&mut s, m, &m.group_objects(id)),
            Item::SavedSelection(id) => {
                // Without design results (the tree does not see them); a click
                // on the row uses them.
                if let Some(r) = m.selection_rules.get(id) {
                    from_objects(&mut s, m, &r.evaluate(m, &Default::default()));
                }
            }
            Item::LoadArea(id) => {
                s.load_areas.insert(id);
                if let Some(a) = m.load_areas.get(id) {
                    s.joints = a.joints.iter().copied().collect();
                }
            }
            // The areas and floor load areas the free load acts on.
            Item::FreeLoad(k) => {
                if let Some(l) = m.free_loads.get(k) {
                    s.areas = l.targets(m).into_iter().map(|t| t.area).collect();
                    s.load_areas = l.load_areas.iter().copied().filter(|&a| m.load_areas.contains(a)).collect();
                }
            }
            // The joints with their own value.
            Item::JointPattern(id) => {
                if let Some(p) = m.joint_patterns.get(id) {
                    s.joints = p.values.keys().copied().filter(|&j| m.joints.contains(j)).collect();
                }
            }
            Item::Storey(id) => {
                if let Some(k) = m.storeys_bottom_up().iter().position(|(sid, _)| *sid == id) {
                    let o = crate::views::storey_objects(m, k + 1);
                    (s.joints, s.frames, s.areas) = (o.joints, o.frames, o.areas);
                }
            }
            Item::SectionCut(id) => {
                if let Some(&keystone_core::CutDefinition::Group { group, .. }) = m.section_cuts.get(id).map(|c| &c.definition) {
                    from_objects(&mut s, m, &m.group_objects(group));
                }
            }
            Item::ResultLine(id) => {
                if let Some(l) = m.result_lines.get(id) {
                    s.areas = l.areas.iter().copied().collect();
                }
            }
            Item::Section(_)
            | Item::ShellSection(_)
            | Item::Case(_)
            | Item::Combo(_)
            | Item::Spectrum(_)
            | Item::TimeFunction(_)
            | Item::Seismic
            | Item::Wind => {}
        },
    }
    s.prune(m);
    s
}

/// Fills `s` with the joints, frames (member sets as their frames), areas and
/// floor load areas of a group or rule result.
fn from_objects(s: &mut Selection, m: &Model, o: &keystone_core::groups::ObjectSet) {
    s.joints = o.joints.clone();
    s.frames = o.frames_with_sets(m);
    s.areas = o.areas.clone();
    s.load_areas = o.load_areas.clone();
    s.openings = o.openings.clone();
}

/// The frames a design node stands for: steel or concrete frames, frames in
/// member sets, frames with design overwrites, or frames the design code does
/// not cover in the current design runs.
pub fn design_frames(state: &State, class: Class) -> BTreeSet<FrameId> {
    match class {
        Class::DesignOverwrites => state.model.frames.ids().filter(|&f| state.design.settings.has_overwrite(f)).collect(),
        Class::DesignUnsupported => crate::design::valid_runs(state)
            .flat_map(|r| r.rows.iter().filter(|row| matches!(row.status, keystone_design::CheckStatus::NotSupported(_))).map(|row| row.frame))
            .collect(),
        c => objects(&state.model, Entry::Node(Node::Class(c))).frames,
    }
}

/// The number of frames of a design node, cheap enough for every repaint
/// (`built` is the count the tree was built with, valid for the model).
pub(crate) fn design_count(state: &State, class: Class, built: usize) -> usize {
    match class {
        Class::DesignOverwrites => {
            let s = &state.design.settings;
            let steel: Box<dyn Iterator<Item = &FrameId>> = match s.steel.code {
                keystone_design::DesignCode::Aisc360_16 => Box::new(s.steel.overrides.keys()),
                keystone_design::DesignCode::En1993_1_1 => Box::new(s.steel.ec3.overrides.keys()),
            };
            let ids: BTreeSet<FrameId> = steel.chain(s.concrete.overrides.keys()).copied().filter(|&f| state.model.frames.contains(f)).collect();
            ids.len()
        }
        Class::DesignUnsupported => design_frames(state, class).len(),
        _ => built,
    }
}

/// What "Select all of this kind" selects: a joint, frame or area stands for
/// its whole class, everything else for [`objects`].
pub(crate) fn kind_objects(m: &Model, entry: Entry) -> Selection {
    match entry {
        Entry::Item(i @ (Item::Joint(_) | Item::Frame(_) | Item::Area(_) | Item::Opening(_))) => objects(m, Entry::Node(Node::Class(i.class()))),
        _ => objects(m, entry),
    }
}

pub(crate) fn count(s: &Selection) -> usize {
    s.joints.len() + s.frames.len() + s.areas.len() + s.openings.len()
}

// Hiding goes through the active window's partial view (`state.visibility`),
// the same mask as View > Show only selection / Hide selection / Show all.

/// Shows only `keep` in the active window (and the joints of its frames and areas).
pub fn show_only(state: &mut State, keep: &Selection) {
    let set = ObjectSet { joints: keep.joints.clone(), frames: keep.frames.clone(), areas: keep.areas.clone() };
    state.visibility.show_only(&state.session.model, &set);
}

/// Hides `objects` in the active window (and joints left without a visible frame or area).
pub fn hide(state: &mut State, objects: &Selection) {
    state.visibility.hide_selection(&state.session.model, objects);
}

/// Shows every object of the active window again.
pub fn show_all(state: &mut State) {
    state.visibility.show_all();
}

/// Points the active window's camera at `sel` with some room around it.
pub fn zoom_to(state: &mut State, sel: &Selection) {
    let rect = state.viewport_rect;
    if !rect.is_positive() {
        return;
    }
    let m = &state.model;
    let mut pts: Vec<[f64; 3]> = sel.joints.iter().filter_map(|&j| m.joints.get(j)).map(|j| j.position).collect();
    for &f in &sel.frames {
        if m.frames.contains(f) {
            let (a, b) = m.frame_endpoints(f);
            pts.extend([a, b]);
        }
    }
    for &a in &sel.areas {
        if m.areas.contains(a) {
            pts.extend(m.area_points(a));
        }
    }
    if pts.is_empty() {
        return;
    }
    let (mut lo, mut hi) = (pts[0], pts[0]);
    for p in &pts {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let (mlo, mhi) = m.bounds();
    let pad = (0.08 * distance(mlo, mhi)).max(0.25 * distance(lo, hi)).max(0.5);
    let mut frame = Vec::with_capacity(8);
    for c in 0..8 {
        let pick = |k: usize, v: [f64; 3], w: [f64; 3]| if c >> k & 1 == 0 { v[k] - pad } else { w[k] + pad };
        frame.push([pick(0, lo, hi), pick(1, lo, hi), pick(2, lo, hi)]);
    }
    state.camera.fit(rect, &frame);
}

/// Deletes the objects or properties of `entry`; properties in use are kept.
pub(crate) fn delete(state: &mut State, entry: Entry) {
    let m = &state.model;
    let class = entry.class();
    match entry {
        Entry::Node(Node::Category(_)) => {}
        // Views of joints, frames and loads by type: nothing to delete there.
        Entry::Node(Node::Class(Class::Supports | Class::Releases | Class::Loads) | Node::SupportsOf(_) | Node::ReleasesOf(_) | Node::LoadsOf(_)) => {
            state.status = "Supports, releases and loads are removed from the objects: select them and use the Assign menu".into();
        }
        _ if class.is_some_and(Class::is_geometry) => {
            let sel = objects(m, entry);
            let n = count(&sel);
            if n == 0 {
                return;
            }
            state.edit(&format!("Deleted {n} object(s)"), |m| {
                m.delete_openings(&sel.openings);
                m.delete_areas(&sel.areas);
                m.delete_frames(&sel.frames);
                m.delete_joints(&sel.joints);
            });
        }
        Entry::Node(Node::Class(c)) => {
            // Only unused items of the protected property classes.
            let unused: Vec<Item> = class_groups(m, c, "")
                .into_iter()
                .flat_map(|g| g.1)
                .map(|(item, _)| item)
                .filter(|&item| !in_use(m, item))
                .collect();
            let kept = c.len(m) - unused.len();
            if unused.is_empty() {
                state.status = format!("Every item of {} is in use; nothing deleted", c.label().to_lowercase());
                return;
            }
            let n = unused.len();
            state.edit(&format!("Deleted {n} unused item(s) of {}", c.label().to_lowercase()), |m| {
                for item in unused {
                    remove(m, item);
                }
            });
            if kept > 0 {
                state.status = format!("Deleted {n} unused item(s); {kept} in use kept");
            }
        }
        Entry::Item(item @ (Item::LoadArea(_) | Item::Seismic | Item::Wind | Item::Storey(_) | Item::SectionCut(_) | Item::ResultLine(_))) => delete_definition(state, item),
        Entry::Item(Item::FreeLoad(k)) => state.edit(&format!("Deleted free load {}", k + 1), |m| {
            if k < m.free_loads.len() {
                m.free_loads.remove(k);
            }
        }),
        Entry::Item(item) => {
            let name = item.name(m).unwrap_or_default().to_string();
            if in_use(m, item) {
                state.status = format!("{} {name} is in use and cannot be deleted", item.noun());
                return;
            }
            state.edit(&format!("Deleted {} {name}", item.noun().to_lowercase()), |m| remove(m, item));
        }
        Entry::Node(_) => {}
    }
}

/// True for properties and functions that something still uses.
pub(crate) fn in_use(m: &Model, item: Item) -> bool {
    match item {
        Item::Material(id) => m.material_in_use(id),
        Item::Section(id) => m.section_in_use(id),
        Item::ShellSection(id) => m.shell_section_in_use(id),
        Item::Spectrum(id) => m.spectrum_in_use(id),
        Item::TimeFunction(id) => m.time_function_in_use(id),
        Item::JointPattern(id) => m.joint_pattern_users(id) > 0,
        // Free loads are deleted one at a time (their positions shift).
        Item::FreeLoad(_) => true,
        _ => false,
    }
}

fn remove(m: &mut Model, item: Item) {
    match item {
        Item::Joint(id) => m.delete_joints(&[id].into()),
        Item::Frame(id) => m.delete_frames(&[id].into()),
        Item::Area(id) => m.delete_areas(&[id].into()),
        Item::Opening(id) => m.delete_openings(&[id].into()),
        Item::Material(id) => {
            m.materials.remove(id);
        }
        Item::Section(id) => m.delete_section(id),
        Item::ShellSection(id) => {
            m.shell_sections.remove(id);
        }
        Item::Diaphragm(id) => m.delete_diaphragm(id),
        Item::Constraint(id) => m.delete_constraint(id),
        // Their joints and frames keep their values.
        Item::SupportType(id) => {
            m.remove_support_type(id);
        }
        Item::ReleaseType(id) => {
            m.remove_release_type(id);
        }
        Item::MemberSet(id) => m.delete_member_set(id),
        Item::Group(id) => {
            m.groups.remove(id);
        }
        Item::SavedSelection(id) => {
            m.selection_rules.remove(id);
        }
        // Deleted through their session commands (see `delete`).
        Item::LoadArea(_) | Item::Seismic | Item::Wind | Item::Storey(_) | Item::SectionCut(_) | Item::ResultLine(_) | Item::FreeLoad(_) => {}
        Item::JointPattern(id) => m.delete_joint_pattern(id),
        Item::Pattern(id) => m.delete_pattern(id),
        Item::Case(id) => m.delete_case(id),
        Item::Combo(id) => m.delete_combo(id),
        Item::Spectrum(id) => {
            m.spectra.remove(id);
        }
        Item::TimeFunction(id) => {
            m.time_functions.remove(id);
        }
    }
}

/// Deletes a floor load area, storey or section cut, or removes the seismic
/// or wind loads with their generated patterns and cases, through the
/// session commands (one undo step each).
fn delete_definition(state: &mut State, item: Item) {
    let name = item.name(&state.model).unwrap_or_default().to_string();
    let changed = match item {
        Item::LoadArea(id) => state.session.delete_load_areas(&[id].into()),
        Item::Seismic => state.session.remove_seismic_loads(),
        Item::Wind => state.session.remove_wind_loads(),
        Item::Storey(id) => {
            let list: Vec<keystone_core::Storey> = state.model.storeys.iter().filter(|(s, _)| *s != id).map(|(_, s)| s.clone()).collect();
            let r = state.session.set_storeys(list);
            state.apply(r);
            return;
        }
        Item::SectionCut(id) => {
            let r = state.session.delete_section_cuts(&[id]);
            state.apply(r);
            return;
        }
        Item::ResultLine(id) => {
            let r = state.session.delete_result_lines(&[id]);
            state.apply(r);
            return;
        }
        _ => return,
    };
    match changed {
        Some(c) => state.after_change(c),
        None => state.status = format!("{} {name}: nothing to delete", item.noun()),
    }
}
