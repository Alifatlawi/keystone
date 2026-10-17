//! Model hygiene: the model check summarised, material and section
//! plausibility, pinned joints, very short or long members, supports.

use super::format::{num, quantity};
use super::loads::endpoints;
use super::{Category, ReviewItem, ReviewOptions, Status};
use keystone_core::check::{self, CheckOptions, IssueKind, ObjectRef, Severity};
use keystone_core::{FrameId, GRAVITY, JointId, MaterialId, Model, Quantity};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub(super) fn check(model: &Model, opts: &ReviewOptions, out: &mut Vec<ReviewItem>) {
    model_check(model, opts, out);
    materials(model, opts, out);
    sections(model, out);
    releases(model, opts, out);
    lengths(model, opts, out);
    supports(model, out);
}

fn model_check(model: &Model, opts: &ReviewOptions, out: &mut Vec<ReviewItem>) {
    let cat = Category::Hygiene;
    let issues = check::check(model, &CheckOptions::default());
    if issues.is_empty() {
        out.push(ReviewItem::new(cat, "hygiene.model_check", Status::Pass, "Model check", "No problems found by Analyze > Check model…"));
        return;
    }
    let mut kinds: Vec<IssueKind> = Vec::new();
    for i in &issues {
        if !kinds.contains(&i.kind) {
            kinds.push(i.kind);
        }
    }
    for kind in kinds {
        let group: Vec<_> = issues.iter().filter(|i| i.kind == kind).collect();
        let worst = group.iter().map(|i| i.severity).min().unwrap_or(Severity::Info);
        let status = match worst {
            Severity::Error => Status::Fail,
            Severity::Warning => Status::Warn,
            Severity::Info => Status::Note,
        };
        let mut objects: Vec<ObjectRef> = Vec::new();
        for o in group.iter().flat_map(|i| i.objects.iter()) {
            if !objects.contains(o) && objects.len() < opts.max_items {
                objects.push(*o);
            }
        }
        let more = if group.len() > 1 { format!(" (and {} more of this kind)", group.len() - 1) } else { String::new() };
        let key = kind.label().to_lowercase().replace(' ', "_");
        out.push(
            ReviewItem::new(cat, format!("hygiene.model_check.{key}"), status, format!("Model check: {}", kind.label()), format!("{}{more}.", group[0].message.trim_end_matches('.')))
                .objects(objects),
        );
    }
}

/// Frames and areas that use each material.
fn users(model: &Model) -> HashMap<MaterialId, Vec<ObjectRef>> {
    let mut map: HashMap<MaterialId, Vec<ObjectRef>> = HashMap::new();
    for (fid, f) in model.frames.iter() {
        if let Some(s) = model.sections.get(f.section) {
            map.entry(s.material).or_default().push(ObjectRef::Frame(fid));
        }
    }
    for (aid, a) in model.areas.iter() {
        if let Some(s) = model.shell_sections.get(a.section) {
            map.entry(s.material).or_default().push(ObjectRef::Area(aid));
        }
    }
    map
}

fn materials(model: &Model, opts: &ReviewOptions, out: &mut Vec<ReviewItem>) {
    let cat = Category::Hygiene;
    let u = &model.display_units;
    let users = users(model);
    let mut checked = 0;
    let mut problems = 0;
    for (mid, m) in model.materials.iter() {
        let Some(objects) = users.get(&mid) else { continue };
        checked += 1;
        let mut findings: Vec<String> = Vec::new();
        if let Some(r) = opts.material_ranges.iter().find(|r| r.kind == m.kind) {
            if m.e < r.e.0 || m.e > r.e.1 {
                findings.push(format!(
                    "E = {} is outside the plausibility range {}–{} for {} (typical values, not code values; a units mix-up?)",
                    quantity(u, Quantity::Stress, m.e),
                    quantity(u, Quantity::Stress, r.e.0),
                    quantity(u, Quantity::Stress, r.e.1),
                    m.kind.label().to_lowercase()
                ));
            }
            if m.unit_mass < r.density.0 || m.unit_mass > r.density.1 {
                findings.push(format!(
                    "mass density {} kg/m³ is outside the plausibility range {}–{} kg/m³",
                    num(m.unit_mass),
                    num(r.density.0),
                    num(r.density.1)
                ));
            }
        }
        // Weight and mass per volume should agree through g.
        let expected = m.unit_mass * GRAVITY;
        if (m.unit_weight - expected).abs() > 0.02 * expected.max(m.unit_weight) && (m.unit_weight > 0.0 || m.unit_mass > 0.0) {
            findings.push(format!(
                "weight per volume {} is not mass per volume × g = {} (self weight and mass disagree)",
                quantity(u, Quantity::UnitWeight, m.unit_weight),
                quantity(u, Quantity::UnitWeight, expected)
            ));
        }
        if !findings.is_empty() {
            problems += 1;
            out.push(
                ReviewItem::new(cat, format!("hygiene.material.{}", m.name), Status::Warn, format!("Material {}", m.name), format!("{}.", capitalise(&findings.join("; "))))
                    .value("E", m.e, Quantity::Stress)
                    .value("Unit weight", m.unit_weight, Quantity::UnitWeight)
                    .objects(objects.iter().copied().take(opts.max_items)),
            );
        }
    }
    if checked > 0 && problems == 0 {
        out.push(ReviewItem::new(
            cat,
            "hygiene.materials",
            Status::Pass,
            "Materials",
            format!("{checked} material(s) in use: E and density within the plausibility ranges, weight = mass × g."),
        ));
    }
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn sections(model: &Model, out: &mut Vec<ReviewItem>) {
    let cat = Category::Hygiene;
    let mut used: BTreeMap<keystone_core::SectionId, Vec<FrameId>> = BTreeMap::new();
    for (fid, f) in model.frames.iter() {
        used.entry(f.section).or_default().push(fid);
    }
    let mut problems = 0;
    for (sid, frames) in &used {
        let Some(s) = model.sections.get(*sid) else { continue };
        let p = s.properties();
        let m = s.modifiers;
        let mut bad: Vec<&str> = Vec::new();
        for (v, name) in [(p.area, "area"), (p.i33, "I33"), (p.i22, "I22"), (p.torsion, "torsion constant J")] {
            if !(v > 0.0) {
                bad.push(name);
            }
        }
        let mut weak: Vec<&str> = Vec::new();
        for (v, name) in [(m.area, "area"), (m.i33, "I33"), (m.i22, "I22"), (m.torsion, "torsion"), (m.as2, "shear area 2"), (m.as3, "shear area 3")] {
            if !(v > 0.0) {
                weak.push(name);
            }
        }
        let objects = frames.iter().map(|&f| ObjectRef::Frame(f));
        if !bad.is_empty() {
            problems += 1;
            out.push(
                ReviewItem::new(cat, format!("hygiene.section.{}", s.name), Status::Fail, format!("Section {}", s.name), format!("Zero or negative {}: the members have no stiffness there.", bad.join(", ")))
                    .objects(objects),
            );
        } else if !weak.is_empty() {
            problems += 1;
            out.push(
                ReviewItem::new(cat, format!("hygiene.section.{}", s.name), Status::Warn, format!("Section {}", s.name), format!("Property modifier of {} is zero or negative.", weak.join(", ")))
                    .objects(objects),
            );
        }
    }
    let mut shells: BTreeMap<keystone_core::ShellSectionId, Vec<ObjectRef>> = BTreeMap::new();
    for (aid, a) in model.areas.iter() {
        shells.entry(a.section).or_default().push(ObjectRef::Area(aid));
    }
    for (sid, areas) in shells {
        let Some(s) = model.shell_sections.get(sid) else { continue };
        if !(s.thickness > 0.0) || !(s.membrane_modifier > 0.0) || !(s.bending_modifier > 0.0) {
            problems += 1;
            out.push(
                ReviewItem::new(cat, format!("hygiene.shell.{}", s.name), Status::Fail, format!("Shell section {}", s.name), "Zero or negative thickness or stiffness modifier.")
                    .objects(areas),
            );
        }
    }
    if problems == 0 && (!used.is_empty() || !model.areas.is_empty()) {
        out.push(ReviewItem::new(cat, "hygiene.sections", Status::Pass, "Sections", "Every section in use has positive area, inertias, torsion constant and modifiers (shells: thickness)."));
    }
}

fn releases(model: &Model, opts: &ReviewOptions, out: &mut Vec<ReviewItem>) {
    let cat = Category::Hygiene;
    // Per joint: (frames meeting, frames released in bending at the joint).
    let mut at: HashMap<JointId, (usize, usize)> = HashMap::new();
    let mut pinned_frames = Vec::new();
    for (fid, f) in model.frames.iter() {
        // Released with no partial-fixity spring (a spring holds the moment).
        let bend = |end_j: bool| f.releases.is_free(end_j, 4) && f.releases.is_free(end_j, 5);
        for (j, end_j) in [(f.joint_i, false), (f.joint_j, true)] {
            let e = at.entry(j).or_default();
            e.0 += 1;
            if bend(end_j) {
                e.1 += 1;
            }
        }
        if bend(false) && bend(true) {
            pinned_frames.push(fid);
        }
        if f.releases.is_free(false, 3) && f.releases.is_free(true, 3) {
            out.push(
                ReviewItem::new(cat, format!("hygiene.torsion_release.{}", f.name), Status::Warn, format!("Frame {}", f.name), "Torsion is released at both ends: the member cannot carry torque and can spin about its axis.")
                    .objects([ObjectRef::Frame(fid)]),
            );
        }
    }
    let areas_at: BTreeSet<JointId> = model.areas.values().flat_map(|a| a.joints.iter().copied()).collect();
    let pinned_joints: Vec<JointId> = at
        .iter()
        .filter(|(j, (n, r))| *n >= 2 && n == r && !areas_at.contains(j) && model.joints.get(**j).is_some_and(|x| !x.restraint[3..].iter().any(|&v| v)))
        .map(|(j, _)| *j)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if !pinned_joints.is_empty() {
        out.push(
            ReviewItem::new(
                cat,
                "hygiene.pinned_joints",
                Status::Note,
                "Pinned joints",
                format!(
                    "{} joint(s) where every frame is released in bending ({} pin-ended member(s)): their stability relies on bracing, walls or the other members; an unbraced set is reported as a mechanism by the analysis.",
                    pinned_joints.len(),
                    pinned_frames.len()
                ),
            )
            .objects(pinned_joints.into_iter().take(opts.max_items).map(ObjectRef::Joint)),
        );
    }
}

fn lengths(model: &Model, opts: &ReviewOptions, out: &mut Vec<ReviewItem>) {
    let cat = Category::Hygiene;
    let u = &model.display_units;
    let mut ls: Vec<(FrameId, f64)> = model
        .frames
        .iter()
        .filter_map(|(id, f)| endpoints(model, f).map(|(a, b)| (id, ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt())))
        .collect();
    if ls.len() < 3 {
        return;
    }
    let mut sorted: Vec<f64> = ls.iter().map(|x| x.1).collect();
    sorted.sort_by(f64::total_cmp);
    let median = sorted[sorted.len() / 2];
    ls.sort_by(|a, b| a.1.total_cmp(&b.1));
    let short: Vec<_> = ls.iter().filter(|x| x.1 < opts.short_member_ratio * median).collect();
    let long: Vec<_> = ls.iter().filter(|x| x.1 > opts.long_member_ratio * median).collect();
    let m = quantity(u, Quantity::Length, median);
    if !short.is_empty() {
        out.push(
            ReviewItem::new(
                cat,
                "hygiene.short_members",
                Status::Note,
                "Very short members",
                format!(
                    "{} frame(s) shorter than {} of the median length {m}, the shortest {}: intended (stubs, links) or joints drawn slightly apart?",
                    short.len(),
                    super::format::percent(opts.short_member_ratio),
                    quantity(u, Quantity::Length, short[0].1)
                ),
            )
            .objects(short.iter().take(opts.max_items).map(|x| ObjectRef::Frame(x.0))),
        );
    }
    if !long.is_empty() {
        out.push(
            ReviewItem::new(
                cat,
                "hygiene.long_members",
                Status::Note,
                "Very long members",
                format!(
                    "{} frame(s) longer than {} × the median length {m}, the longest {}: are they divided where other members cross them?",
                    long.len(),
                    num(opts.long_member_ratio),
                    quantity(u, Quantity::Length, long[long.len() - 1].1)
                ),
            )
            .objects(long.iter().rev().take(opts.max_items).map(|x| ObjectRef::Frame(x.0))),
        );
    }
    if short.is_empty() && long.is_empty() {
        out.push(ReviewItem::new(
            cat,
            "hygiene.member_lengths",
            Status::Pass,
            "Member lengths",
            format!("No frame is shorter than {} or longer than {} × the median length {m}.", super::format::percent(opts.short_member_ratio), num(opts.long_member_ratio)),
        ));
    }
}

fn supports(model: &Model, out: &mut Vec<ReviewItem>) {
    use keystone_core::restraint;
    let cat = Category::Hygiene;
    let (mut fixed, mut pinned, mut roller, mut partial, mut springs) = (0, 0, 0, 0, 0);
    let mut objects = Vec::new();
    for (jid, j) in model.joints.iter() {
        let has_spring = j.spring.iter().any(|&k| k > 0.0);
        if !j.restraint.iter().any(|&r| r) && !has_spring {
            continue;
        }
        objects.push(ObjectRef::Joint(jid));
        if has_spring {
            springs += 1;
        }
        match j.restraint {
            r if r == restraint::FIXED => fixed += 1,
            r if r == restraint::PINNED => pinned += 1,
            r if r == restraint::ROLLER_Z => roller += 1,
            r if r.iter().any(|&v| v) => partial += 1,
            _ => {}
        }
    }
    let n = objects.len();
    // Line supports on area edges.
    let mut lines = 0;
    for (aid, a) in model.areas.iter() {
        let k = a.edges.iter().filter(|e| e.support.is_some_and(|s| !s.is_empty())).count();
        if k > 0 {
            lines += k;
            objects.push(ObjectRef::Area(aid));
        }
    }
    if n == 0 && lines == 0 {
        out.push(ReviewItem::new(cat, "hygiene.supports", Status::Fail, "Supports", "The model has no supports or springs."));
        return;
    }
    let mut parts = Vec::new();
    for (count, label) in [(fixed, "fixed"), (pinned, "pinned"), (roller, "vertical roller"), (partial, "other partial restraint"), (springs, "with springs")] {
        if count > 0 {
            parts.push(format!("{count} {label}"));
        }
    }
    if lines > 0 {
        parts.push(format!("{lines} line support(s) on area edges"));
    }
    let status = if fixed + pinned + partial + springs + lines == 0 { Status::Warn } else { Status::Pass };
    out.push(
        ReviewItem::new(
            cat,
            "hygiene.supports",
            status,
            "Supports",
            format!(
                "{n} supported joint(s): {}{}",
                parts.join(", "),
                if status == Status::Warn { ". Only vertical rollers: nothing resists horizontal loads." } else { "." }
            ),
        )
        .value("Supported joints", n as f64, Quantity::Dimensionless)
        .objects(objects),
    );
}
