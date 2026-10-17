//! Named property sets through the session: frame and area modifier sets
//! assigned to selections, edits followed by their objects, undo, the model
//! file round trip, and the same analysis as directly assigned modifiers.

use keystone_core::*;
use keystone_session::Session;
use std::collections::BTreeSet;

fn beams(m: &Model) -> BTreeSet<FrameId> {
    let beam = m.sections.find("BEAM").unwrap();
    m.frames.iter().filter(|(_, f)| f.section == beam).map(|(id, _)| id).collect()
}

#[test]
fn frame_modifier_sets_are_assigned_edited_and_undone() {
    let mut s = Session::new(templates::with_legacy_test_combinations(templates::portal_frame_2d(2, 6.0, 2, 3.5)));
    let cracked = PropertyModifiers { i33: 0.35, i22: 0.35, ..PropertyModifiers::ONE };
    s.add_frame_modifier_set(FrameModifierSet { name: "Cracked beams".into(), modifiers: cracked }).unwrap();
    assert!(s.add_frame_modifier_set(FrameModifierSet { name: "Cracked beams".into(), modifiers: cracked }).is_err(), "unique names");
    assert!(s.add_frame_modifier_set(FrameModifierSet { name: "Bad".into(), modifiers: PropertyModifiers { i33: -1.0, ..cracked } }).is_err());
    let id = s.model.frame_modifier_sets.find("Cracked beams").unwrap();
    let b = beams(&s.model);
    assert!(s.assign_frame_modifier_set(&BTreeSet::new(), id).is_err(), "select frames first");
    let c = s.assign_frame_modifier_set(&b, id).unwrap().unwrap();
    assert_eq!(c.description, format!("Assigned frame modifier set Cracked beams to {} frame(s)", b.len()));
    assert!(b.iter().all(|&f| s.model.frames[f].modifiers == Some(cracked)));

    // The analysis is that of directly assigned modifiers.
    let mut direct = Session::new(templates::with_legacy_test_combinations(templates::portal_frame_2d(2, 6.0, 2, 3.5)));
    direct.assign_frame_modifiers(&b, Some(cracked)).unwrap();
    s.analyze().unwrap();
    direct.analyze().unwrap();
    assert_eq!(s.results.as_ref().unwrap().cases, direct.results.as_ref().unwrap().cases);

    // Editing the set changes its frames in one step; undo restores them.
    let half = PropertyModifiers { i33: 0.5, ..PropertyModifiers::ONE };
    let c = s.edit_frame_modifier_set(id, FrameModifierSet { name: "Cracked beams".into(), modifiers: half }).unwrap().unwrap();
    assert_eq!(c.description, format!("Edited frame modifier set Cracked beams ({} frame(s))", b.len()));
    assert!(b.iter().all(|&f| s.model.frames[f].modifiers == Some(half)));
    s.undo();
    assert!(b.iter().all(|&f| s.model.frames[f].modifiers == Some(cracked)));
    // Deleting keeps the values.
    s.delete_frame_modifier_set(id).unwrap();
    assert!(s.model.frame_modifier_sets.is_empty());
    assert!(b.iter().all(|&f| s.model.frames[f].modifiers == Some(cracked) && s.model.frames[f].modifier_set.is_none()));
}

#[test]
fn area_modifier_sets_and_the_model_file() {
    let mut s = Session::new(templates::slab_building(1, 6.0, 1, 5.0, 1, 3.0, 2));
    let plain = s.to_document_string().unwrap();
    assert!(!plain.contains("modifier_set"), "files without sets are unchanged");
    let slab = ShellModifiers { m11: 0.25, m22: 0.25, m12: 0.25, ..ShellModifiers::ONE };
    s.add_area_modifier_set(AreaModifierSet { name: "Cracked slab".into(), modifiers: slab }).unwrap();
    s.add_frame_modifier_set(FrameModifierSet { name: "Columns".into(), modifiers: PropertyModifiers { i22: 0.7, i33: 0.7, ..PropertyModifiers::ONE } })
        .unwrap();
    let id = s.model.area_modifier_sets.find("Cracked slab").unwrap();
    let areas: BTreeSet<AreaId> = s.model.areas.ids().collect();
    s.assign_area_modifier_set(&areas, id).unwrap();
    assert!(areas.iter().all(|&a| s.model.area_modifier_set_of(a) == Some(id)));
    // A direct assignment ends the membership of that area only.
    let first = *areas.iter().next().unwrap();
    s.assign_area_modifiers(&BTreeSet::from([first]), Some(ShellModifiers { m11: 0.5, ..ShellModifiers::ONE })).unwrap();
    assert_eq!(s.model.area_modifier_set_of(first), None);
    assert_eq!(s.model.area_modifier_set_usage()[&id].len(), areas.len() - 1);

    let text = s.to_document_string().unwrap();
    let back = Session::from_document_str(&text).unwrap();
    assert_eq!(back.model.area_modifier_sets, s.model.area_modifier_sets);
    assert_eq!(back.model.frame_modifier_sets, s.model.frame_modifier_sets);
    assert_eq!(back.model.area_modifier_set_usage(), s.model.area_modifier_set_usage());
    assert_eq!(back.model, s.model);
}
