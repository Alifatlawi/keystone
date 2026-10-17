//! Concrete member sets: several frame objects designed as one member
//! (ACI 318-19 and EN 1992-1-1). The reference is the same member modelled
//! as one frame.

use keystone_core::groups::member_set::create_member_set;
use keystone_core::*;
use keystone_design::common::member_sets::concrete_frame_result;
use keystone_design::concrete::aci318::{ConcreteDesignSettings, ConcreteMemberType};
use keystone_design::*;
use std::collections::BTreeSet;

fn set_of(m: &mut Model, frames: &[FrameId]) {
    let sel: BTreeSet<FrameId> = frames.iter().copied().collect();
    create_member_set(m, &sel, Some("C1")).unwrap();
}

/// A 7 m concrete column 400 × 400 (pinned base, top held laterally) under
/// 2000 kN and end moments 80 / 40 kN·m, drawn as `pieces` frames.
fn column(pieces: usize) -> (Model, Vec<FrameId>, Vec<ResultSource>) {
    let mut m = Model::new("Column");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let conc = m.materials.insert(Material::concrete("C30", 30.0e6));
    let sec = m.sections.insert(FrameSection::new("C400", conc, SectionShape::Rectangle { depth: 0.4, width: 0.4 }));
    let (p, c) = m.add_pattern_with_case("DEAD", PatternType::Dead, 0.0);
    let base = m.add_joint([0.0, 0.0, 0.0]);
    let top = m.add_joint([0.0, 0.0, 7.0]);
    m.joints[base].restraint = restraint::PINNED;
    m.joints[top].restraint = [true, true, false, false, false, false];
    let f = m.add_frame(base, top, sec);
    m.add_joint_load(p, top, [0.0, 0.0, -2000.0e3, 0.0, 80.0e3, 0.0]);
    m.add_joint_load(p, base, [0.0, 0.0, 0.0, 0.0, -40.0e3, 0.0]);
    m.options.output_stations = 30 / pieces + 1;
    let frames = if pieces > 1 { edit::divide_frame(&mut m, f, pieces) } else { vec![f] };
    (m, frames, vec![ResultSource::Case(c)])
}

fn settings(code: ConcreteCode) -> DesignSettings {
    let mut s = DesignSettings::default();
    s.set_concrete_code(code);
    s.concrete.defaults.member_type = ConcreteMemberType::Column;
    s
}

fn design(m: &Model, sources: &[ResultSource], s: &DesignSettings) -> ConcreteResults {
    let r = keystone_solver::analyze(m).unwrap();
    design_concrete_model(m, &r, sources, s.concrete_edition(), &s.concrete)
}

#[test]
fn column_set_has_the_slenderness_of_the_whole_length() {
    for code in [ConcreteCode::Aci318_19, ConcreteCode::En1992_1_1] {
        let s = settings(code);
        let (single, _, sources) = column(1);
        let reference = design(&single, &sources, &s);
        let (mut m, pieces, sources) = column(2);
        let alone = design(&m, &sources, &s);
        set_of(&mut m, &pieces);
        let set = design(&m, &sources, &s);
        match (reference, alone, set) {
            (ConcreteResults::Aci318_19(r), ConcreteResults::Aci318_19(a), ConcreteResults::Aci318_19(st)) => {
                let k = |d: &concrete::aci318::ConcreteDesign| d.column.as_ref().unwrap().klu_r_max;
                assert!((k(&st[0]) - k(&r[0])).abs() < 1e-9, "{} {}", k(&st[0]), k(&r[0]));
                assert!((k(&a[0]) - 0.5 * k(&r[0])).abs() < 1e-9);
                assert!((st[0].ratio.unwrap() - r[0].ratio.unwrap()).abs() < 1e-6 * r[0].ratio.unwrap());
                assert_eq!(st[1].ratio, st[0].ratio);
                assert!(st[0].notes[0].contains("member set C1"), "{:?}", st[0].notes);
                let t = st[1].trace.as_ref().unwrap();
                assert!(t.title.contains("member set C1"), "{}", t.title);
            }
            (ConcreteResults::En1992_1_1(r), ConcreteResults::En1992_1_1(a), ConcreteResults::En1992_1_1(st)) => {
                let l = |d: &concrete::en1992::Ec2Design| d.column.as_ref().unwrap().lambda_max;
                assert!((l(&st[0]) - l(&r[0])).abs() < 1e-9);
                assert!((l(&a[0]) - 0.5 * l(&r[0])).abs() < 1e-9);
                assert!((st[0].ratio.unwrap() - r[0].ratio.unwrap()).abs() < 1e-6 * r[0].ratio.unwrap());
                assert_eq!(st[1].ratio, st[0].ratio);
            }
            _ => unreachable!(),
        }
    }
}

#[test]
fn station_traces_and_stations_follow_the_set() {
    let s = settings(ConcreteCode::Aci318_19);
    let (mut m, pieces, sources) = column(2);
    set_of(&mut m, &pieces);
    let r = keystone_solver::analyze(&m).unwrap();
    let (fr, _) = concrete_frame_result(&m, pieces[1], &r, sources[0], EnvelopeSide::Max).unwrap();
    assert_eq!(fr.stations.len(), 32);
    assert!((fr.stations.last().unwrap() - 7.0).abs() < 1e-12);
    let t = trace_concrete_frame_at(&m, pieces[1], &r, sources[0], EnvelopeSide::Max, 31, s.concrete_edition(), &s.concrete).unwrap();
    assert!(t.title.contains("member set C1") && t.title.contains("x = 7.000 m"), "{}", t.title);
    assert!(t.sections[0].heading == "Member set");
}

/// Two-span continuous T-beam (Tee section 1200 × 120 flange, 300 × 600) with
/// a uniform load: as one set, the hogging region over the middle support is
/// closed by points of zero moment on both sides (EN 1992-1-1 5.3.2.1).
#[test]
fn continuous_tee_set_measures_l0_across_the_support() {
    let mut m = templates::continuous_beam(&[6.0, 6.0]);
    let conc = m.materials.find("CONC").unwrap();
    let beam = m.sections.find("BEAM").unwrap();
    m.sections[beam].material = conc;
    m.sections[beam].shape = SectionShape::Tee { depth: 0.6, flange_width: 1.2, flange_thickness: 0.12, web_thickness: 0.3, root_radius: 0.0 };
    m.options.output_stations = 25;
    let frames: Vec<FrameId> = m.frames.ids().collect();
    let case = ResultSource::Case(m.cases.find("DEAD").unwrap());
    let mut s = DesignSettings::default();
    s.set_concrete_code(ConcreteCode::En1992_1_1);
    let r = keystone_solver::analyze(&m).unwrap();
    // Alone: the support end of span 1 (last station) reaches the support with hogging.
    let alone = trace_concrete_frame_at(&m, frames[0], &r, case, EnvelopeSide::Max, 24, s.concrete_edition(), &s.concrete).unwrap();
    let text = format!("{alone:?}");
    assert!(text.contains("upper bound"), "alone");
    set_of(&mut m, &frames);
    let r = keystone_solver::analyze(&m).unwrap();
    let set = trace_concrete_frame_at(&m, frames[0], &r, case, EnvelopeSide::Max, 24, s.concrete_edition(), &s.concrete).unwrap();
    let text = format!("{set:?}");
    assert!(text.contains("hogging region") && !text.contains("upper bound"), "set");
    // For a two-span beam under uniform load the hogging zone extends 0.25·l on each side
    // of the support (zero moment at x = 0.75·l): l0 = 0.5·6 = 3 m.
    let l0 = set
        .steps()
        .find_map(|st| match st {
            keystone_design::common::trace::TraceStep::Value { symbol, value, .. } if symbol == "l0" => Some(*value),
            _ => None,
        })
        .unwrap();
    // (Shear deformation of the frames moves the zero points slightly: 2.97 m.)
    assert!((l0 - 3.0).abs() < 0.05, "{l0}");
    let _: &ConcreteDesignSettings = &s.concrete;
}
