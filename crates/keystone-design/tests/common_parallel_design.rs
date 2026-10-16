//! Whole-model design runs check their members in parallel: the results must
//! be exactly those of checking the members one by one, in frame order, on
//! every run; and a run without calculation records ([`Traces::Skip`]) must
//! differ from one with records only by the records, which designing one
//! member again gives back unchanged.

use keystone_core::groups::member_set::create_member_set;
use keystone_core::*;
use keystone_design::*;
use std::collections::BTreeSet;

/// A 3D steel frame (gravity combinations and a response spectrum) with
/// member sets: two beams split into pieces and designed as one member each,
/// and a set whose pieces have different sections (designed frame by frame).
fn steel_building() -> (Model, keystone_solver::AnalysisResults, Vec<ResultSource>) {
    let mut m = templates::space_frame(3, 6.0, 2, 5.0, 3, 3.5);
    let horizontal: Vec<FrameId> = m
        .frames
        .ids()
        .filter(|&f| {
            let (a, b) = m.frame_endpoints(f);
            (a[2] - b[2]).abs() < 1e-9
        })
        .collect();
    for (k, &f) in horizontal.iter().take(3).enumerate() {
        let pieces = edit::divide_frame(&mut m, f, 2 + k % 2);
        let sel: BTreeSet<FrameId> = pieces.iter().copied().collect();
        create_member_set(&mut m, &sel, Some(&format!("S{k}"))).unwrap();
        if k == 2 {
            // Different sections: the set is designed frame by frame.
            let column = m.frames.ids().find(|&c| !horizontal.contains(&c)).unwrap();
            m.frames[pieces[0]].section = m.frames[column].section;
        }
    }
    let results = keystone_solver::analyze(&m).unwrap();
    let sources = DesignSettings::default().steel_sources(&m);
    (m, results, sources)
}

/// The slab building of the templates with concrete columns and beams.
fn concrete_building() -> (Model, keystone_solver::AnalysisResults, Vec<ResultSource>) {
    let mut m = templates::slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2);
    let conc = m.materials.find("CONC").unwrap();
    let column = m.sections.insert(FrameSection::new("C500", conc, SectionShape::Rectangle { depth: 0.5, width: 0.5 }));
    let beam = m.sections.insert(FrameSection::new("B600x350", conc, SectionShape::Rectangle { depth: 0.6, width: 0.35 }));
    let ids: Vec<FrameId> = m.frames.ids().collect();
    for f in ids {
        let (a, b) = m.frame_endpoints(f);
        m.frames[f].section = if (a[2] - b[2]).abs() < 1e-9 { beam } else { column };
    }
    let results = keystone_solver::analyze(&m).unwrap();
    let sources = DesignSettings::default().concrete_sources(&m);
    (m, results, sources)
}

/// The JSON of a result: equal text means equal numbers to the last bit.
fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap()
}

fn steel_frames(m: &Model) -> Vec<FrameId> {
    m.frames
        .iter()
        .filter(|(_, f)| m.sections.get(f.section).and_then(|s| m.materials.get(s.material)).is_some_and(|x| x.kind == MaterialKind::Steel))
        .map(|(id, _)| id)
        .collect()
}

fn without_traces(r: &SteelCheckResults) -> SteelCheckResults {
    let mut r = r.clone();
    match &mut r {
        SteelCheckResults::Aisc360_16(v) => v.iter_mut().for_each(|c| c.trace = None),
        SteelCheckResults::En1993_1_1(v) => v.iter_mut().for_each(|c| c.trace = None),
    }
    r
}

#[test]
fn parallel_steel_design_equals_member_by_member() {
    let (m, results, sources) = steel_building();
    assert!(m.member_sets.len() == 3);
    let frames = steel_frames(&m);
    for choice in [SteelCodeChoice::AiscLrfd, SteelCodeChoice::AiscAsd, SteelCodeChoice::En1993] {
        let mut s = DesignSettings::default();
        s.set_steel_choice(choice);
        let all = check_steel_model(&m, &results, &sources, &s.steel);
        assert_eq!(all.len(), frames.len());
        // One by one, in frame order: each member's result as the run has it.
        for (k, &f) in frames.iter().enumerate() {
            let one = check_steel_frame(&m, f, &results, &sources, &s.steel);
            let (a, b) = match (&all, &one) {
                (SteelCheckResults::Aisc360_16(a), SteelCheckResults::Aisc360_16(b)) => (json(&a[k]), json(&b[0])),
                (SteelCheckResults::En1993_1_1(a), SteelCheckResults::En1993_1_1(b)) => (json(&a[k]), json(&b[0])),
                _ => unreachable!(),
            };
            assert_eq!(a, b, "{choice:?}: frame {}", m.frames.name_of(f));
        }
        // Every run gives the same bits.
        for _ in 0..3 {
            assert_eq!(json(&check_steel_model(&m, &results, &sources, &s.steel)), json(&all));
        }
        // Without records: the same results, no records.
        let lean = check_steel_model_with(&m, &results, &sources, &s.steel, Traces::Skip);
        assert_eq!(json(&lean), json(&without_traces(&all)));
        assert!((0..lean.len()).all(|k| lean.trace(k).is_none()));
        assert!((0..all.len()).filter(|&k| all.trace(k).is_some()).count() > frames.len() / 2);
    }
}

#[test]
fn parallel_concrete_design_equals_member_by_member() {
    let (m, results, sources) = concrete_building();
    let s = DesignSettings::default();
    let frames: Vec<FrameId> = m
        .frames
        .iter()
        .filter(|(_, f)| m.sections.get(f.section).and_then(|s| m.materials.get(s.material)).is_some_and(|x| x.kind == MaterialKind::Concrete))
        .map(|(id, _)| id)
        .collect();
    assert!(frames.len() > 10);
    for code in [ConcreteCode::Aci318_19, ConcreteCode::En1992_1_1] {
        let all = design_concrete_model(&m, &results, &sources, code, &s.concrete);
        assert_eq!(all.len(), frames.len());
        for (k, &f) in frames.iter().enumerate() {
            let one = design_concrete_frame(&m, f, &results, &sources, code, &s.concrete);
            let (a, b) = match (&all, &one) {
                (ConcreteResults::Aci318_19(a), ConcreteResults::Aci318_19(b)) => (json(&a[k]), json(&b[0])),
                (ConcreteResults::En1992_1_1(a), ConcreteResults::En1992_1_1(b)) => (json(&a[k]), json(&b[0])),
                _ => unreachable!(),
            };
            assert_eq!(a, b, "{code:?}: frame {}", m.frames.name_of(f));
        }
        for _ in 0..3 {
            assert_eq!(json(&design_concrete_model(&m, &results, &sources, code, &s.concrete)), json(&all));
        }
        let lean = design_concrete_model_with(&m, &results, &sources, code, &s.concrete, Traces::Skip);
        let mut stripped = all.clone();
        match &mut stripped {
            ConcreteResults::Aci318_19(v) => v.iter_mut().for_each(|d| d.trace = None),
            ConcreteResults::En1992_1_1(v) => v.iter_mut().for_each(|d| d.trace = None),
        }
        assert_eq!(json(&lean), json(&stripped));
        assert!((0..all.len()).filter(|&k| all.trace(k).is_some()).count() > frames.len() / 2);
    }
}
