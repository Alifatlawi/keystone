//! Member sets: several frame objects designed as one member.
//!
//! The reference in each test is the same member modelled as one frame: a
//! set of pieces must give exactly its ratio, governing check and Cb / C1,
//! whichever way the pieces are drawn.

use keystone_core::groups::member_set::create_member_set;
use keystone_core::*;
use keystone_design::EnvelopeSide;
use keystone_design::common::member_sets::{steel_frame_result, trace_steel_at};
use keystone_design::common::trace::TraceStep;
use keystone_design::*;
use std::collections::BTreeSet;

/// Reverses a frame (joints swapped, relative load positions mirrored).
fn reverse(m: &mut Model, f: FrameId) {
    let fr = &mut m.frames[f];
    std::mem::swap(&mut fr.joint_i, &mut fr.joint_j);
    std::mem::swap(&mut fr.releases.i, &mut fr.releases.j);
    for l in m.frame_loads.iter_mut().filter(|l| l.frame == f) {
        l.kind = match l.kind.clone() {
            FrameLoadKind::Distributed {
                direction,
                start,
                end,
                value_start,
                value_end,
            } => FrameLoadKind::Distributed {
                direction,
                start: 1.0 - end,
                end: 1.0 - start,
                value_start: value_end,
                value_end: value_start,
            },
            FrameLoadKind::Point {
                direction,
                at,
                value,
            } => FrameLoadKind::Point {
                direction,
                at: 1.0 - at,
                value,
            },
            k => k,
        };
    }
}

/// Simply supported 8 m beam (dead 5 kN/m plus self-weight, live 10 kN/m),
/// unbraced over its length, drawn as `pieces` frames; with `reversed`, the
/// second piece is drawn from right to left. Output stations every 1/60 of
/// the span whatever the number of pieces (1 to 3), so diagrams interpolate
/// alike.
fn beam(pieces: usize, reversed: bool) -> (Model, Vec<FrameId>, Vec<ResultSource>) {
    let mut m = templates::continuous_beam(&[8.0]);
    // The fixed combinations of the templates before T-E (see legacy_test_combinations).
    templates::legacy_test_combinations(&mut m);
    m.options.output_stations = 60 / pieces + 1;
    let f = m.frames.first_id().unwrap();
    let frames = if pieces > 1 {
        edit::divide_frame(&mut m, f, pieces)
    } else {
        vec![f]
    };
    if reversed {
        reverse(&mut m, frames[1]);
    }
    let combos = m.combos.ids().map(ResultSource::Combo).collect();
    (m, frames, combos)
}

fn set_of(m: &mut Model, frames: &[FrameId]) {
    let sel: BTreeSet<FrameId> = frames.iter().copied().collect();
    create_member_set(m, &sel, Some("B1")).unwrap();
}

fn aisc_checks(m: &Model, combos: &[ResultSource], s: &SteelDesignSettings) -> Vec<MemberCheck> {
    let r = keystone_solver::analyze(m).unwrap();
    match check_steel_model(m, &r, combos, s) {
        SteelCheckResults::Aisc360_16(v) => v,
        _ => unreachable!(),
    }
}

fn ec3_checks(
    m: &Model,
    combos: &[ResultSource],
    s: &SteelDesignSettings,
) -> Vec<steel::en1993::Ec3MemberCheck> {
    let r = keystone_solver::analyze(m).unwrap();
    match check_steel_model(m, &r, combos, s) {
        SteelCheckResults::En1993_1_1(v) => v,
        _ => unreachable!(),
    }
}

fn traced(t: &common::trace::CheckTrace, symbol: &str) -> Vec<f64> {
    t.steps()
        .filter_map(|s| match s {
            TraceStep::Value {
                symbol: sym, value, ..
            } if sym == symbol => Some(*value),
            _ => None,
        })
        .collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1e-12)
}

#[test]
fn split_beam_set_equals_single_frame_aisc() {
    let settings = SteelDesignSettings::default();
    let (single, f, combos) = beam(1, false);
    let reference = aisc_checks(&single, &combos, &settings).remove(0);
    assert!(
        reference.ratio > 0.3,
        "the beam is loaded: {}",
        reference.ratio
    );

    for reversed in [false, true] {
        let (mut m, pieces, combos) = beam(2, reversed);
        // Designed frame by frame, each half has Lb = 4 m: a smaller ratio.
        let alone = aisc_checks(&m, &combos, &settings);
        assert!(
            alone.iter().all(|c| c.ratio < reference.ratio - 0.01),
            "{} vs {}",
            alone[0].ratio,
            reference.ratio
        );

        set_of(&mut m, &pieces);
        let checks = aisc_checks(&m, &combos, &settings);
        assert_eq!(checks.len(), 2);
        for c in &checks {
            assert!(pieces.contains(&c.frame));
            assert!(
                close(c.ratio, reference.ratio),
                "reversed {reversed}: {} vs {}",
                c.ratio,
                reference.ratio
            );
            assert!((c.length - 8.0).abs() < 1e-9);
            let g = c.governing.as_ref().unwrap();
            let rg = reference.governing.as_ref().unwrap();
            assert_eq!(g.equation, rg.equation);
            assert!(
                (g.station - rg.station).abs() < 1e-9,
                "governing at midspan"
            );
            assert!(c.notes[0].contains("member set B1"), "{:?}", c.notes);
            let t = c.trace.as_ref().unwrap();
            assert!(t.title.contains("member set B1"), "{}", t.title);
            // Hand calculation: Cb of a parabolic moment diagram over the whole
            // span, 12.5 / (2.5 + 3·0.75 + 4·1 + 3·0.75) = 1.136 (F1-1).
            let cb = traced(t, "Cb")[0];
            assert!((cb - 12.5 / 11.0).abs() < 2e-3, "Cb = {cb}");
            assert_eq!(traced(t, "Lb")[0], 8.0);
        }
    }
    assert_eq!(f.len(), 1);
}

#[test]
fn split_beam_set_equals_single_frame_ec3() {
    let settings = SteelDesignSettings {
        code: DesignCode::En1993_1_1,
        ..Default::default()
    };
    let (single, _, combos) = beam(1, false);
    let reference = ec3_checks(&single, &combos, &settings).remove(0);
    let rm = reference.member.as_ref().unwrap();
    for reversed in [false, true] {
        let (mut m, pieces, combos) = beam(2, reversed);
        set_of(&mut m, &pieces);
        for c in ec3_checks(&m, &combos, &settings) {
            assert!(
                close(c.ratio, reference.ratio),
                "reversed {reversed}: {} vs {}",
                c.ratio,
                reference.ratio
            );
            let mem = c.member.as_ref().unwrap();
            // C1 from the moment diagram of the whole span (a parabola: about 1.13).
            assert!(
                close(mem.ltb.c1, rm.ltb.c1),
                "C1 {} vs {}",
                mem.ltb.c1,
                rm.ltb.c1
            );
            assert!((mem.ltb.c1 - 1.13).abs() < 0.03, "C1 = {}", mem.ltb.c1);
            assert_eq!(mem.segment, (0.0, 8.0));
            assert!(c.trace.as_ref().unwrap().title.contains("member set B1"));
        }
    }
}

#[test]
fn diagrams_of_reversed_pieces_line_up() {
    let (single, f, combos) = beam(1, false);
    let rs = keystone_solver::analyze(&single).unwrap();
    let (mut m, pieces, _) = beam(3, true);
    set_of(&mut m, &pieces);
    let r = keystone_solver::analyze(&m).unwrap();
    let interp = |xs: &[f64], ys: &[f64], x: f64| steel::aisc360::interaction::interpolate(xs, ys, x);
    for &src in &combos {
        for side in [EnvelopeSide::Max, EnvelopeSide::Min] {
            let (set, _) = steel_frame_result(&m, pieces[1], &r, src, side).unwrap();
            let (one, _) = steel_frame_result(&single, f[0], &rs, src, side).unwrap();
            assert!(
                set.stations.windows(2).all(|w| w[1] >= w[0]),
                "stations increase along the set"
            );
            assert!((set.stations.last().unwrap() - 8.0).abs() < 1e-9);
            for k in [0usize, 1, 2, 5] {
                let ref_col: Vec<f64> = one.forces.iter().map(|v| v[k]).collect();
                let scale = ref_col.iter().fold(1.0f64, |a, v| a.max(v.abs()));
                for (x, v) in set.stations.iter().zip(&set.forces) {
                    let expected = interp(&one.stations, &ref_col, *x);
                    // Shear jumps nowhere here: every component is continuous.
                    assert!(
                        (v[k] - expected).abs() < 1e-6 * scale,
                        "component {k} at x = {x}: {} vs {expected}",
                        v[k]
                    );
                }
            }
        }
    }
}

/// Pinned column, 7 m, braced at the top only, with an axial load,
/// drawn as `pieces` frames (a column through two storeys without a floor
/// bracing it at mid-height).
fn column(pieces: usize) -> (Model, Vec<FrameId>, Vec<ResultSource>) {
    let mut m = Model::new("Column");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let steel = m
        .materials
        .insert(Material::steel("STEEL", 345.0e6, 450.0e6));
    let sec = m.sections.insert(FrameSection::new(
        "COL",
        steel,
        SectionShape::ISection {
            depth: 0.30,
            flange_width: 0.30,
            flange_thickness: 0.019,
            web_thickness: 0.011,
            root_radius: 0.0,
        },
    ));
    let (p, c) = m.add_pattern_with_case("DEAD", PatternType::Dead, 0.0);
    let base = m.add_joint([0.0, 0.0, 0.0]);
    let top = m.add_joint([0.0, 0.0, 7.0]);
    m.joints[base].restraint = restraint::PINNED;
    m.joints[top].restraint = [true, false, false, false, false, false];
    let f = m.add_frame(base, top, sec);
    m.add_joint_load(p, top, [0.0, 0.0, -900.0e3, 0.0, 0.0, 0.0]);
    let frames = if pieces > 1 {
        edit::divide_frame(&mut m, f, pieces)
    } else {
        vec![f]
    };
    (m, frames, vec![ResultSource::Case(c)])
}

#[test]
fn two_storey_column_buckles_over_the_set_length() {
    let settings = SteelDesignSettings::default();
    let (single, _, combos) = column(1);
    let reference = aisc_checks(&single, &combos, &settings).remove(0);
    let (mut m, pieces, combos) = column(2);
    let alone = aisc_checks(&m, &combos, &settings);
    set_of(&mut m, &pieces);
    let set = aisc_checks(&m, &combos, &settings);
    // Hand check: compression only, so the ratio is Pr / φPn with
    // Lc = 7 m for the set and 3.5 m for each piece alone.
    let cap = |c: &MemberCheck| c.capacity.as_ref().unwrap().compression.available;
    assert!(
        close(cap(&set[0]), cap(&reference)),
        "{} vs {}",
        cap(&set[0]),
        cap(&reference)
    );
    assert!(cap(&alone[0]) > 1.2 * cap(&reference));
    assert!(close(set[0].ratio, 900.0e3 / cap(&reference)));
    assert!(close(set[1].ratio, set[0].ratio));
    let t = set[0].trace.as_ref().unwrap();
    assert_eq!(traced(t, "Lc22")[0], 7.0);
}

#[test]
fn overwrites_of_the_first_frame_apply_to_the_set() {
    let mut settings = SteelDesignSettings::default();
    let (single, f, combos) = beam(1, false);
    // Lateral bracing at mid-span, given as an overwrite on the second piece.
    settings.overrides.insert(
        f[0],
        SteelDesignParams {
            unbraced_length_ratio_ltb: 0.5,
            ..Default::default()
        },
    );
    let reference = aisc_checks(&single, &combos, &settings).remove(0);
    let (mut m, pieces, combos) = beam(2, true);
    set_of(&mut m, &pieces);
    settings.overrides.clear();
    settings.overrides.insert(
        pieces[1],
        SteelDesignParams {
            unbraced_length_ratio_ltb: 0.5,
            ..Default::default()
        },
    );
    let set = aisc_checks(&m, &combos, &settings);
    assert!(
        close(set[0].ratio, reference.ratio),
        "{} vs {}",
        set[0].ratio,
        reference.ratio
    );
    assert!(close(set[1].ratio, reference.ratio));
}

#[test]
fn sets_that_are_not_one_member_are_designed_frame_by_frame() {
    let settings = SteelDesignSettings::default();
    let (mut m, pieces, combos) = beam(2, false);
    let other = m.sections.find("COL").unwrap();
    m.frames[pieces[1]].section = other;
    let alone = aisc_checks(&m, &combos, &settings);
    set_of(&mut m, &pieces);
    let checks = aisc_checks(&m, &combos, &settings);
    assert!(close(checks[0].ratio, alone[0].ratio));
    assert!(
        checks[0]
            .notes
            .iter()
            .any(|n| n.contains("designed frame by frame") && n.contains("different sections")),
        "{:?}",
        checks[0].notes
    );
}

#[test]
fn station_traces_follow_the_set() {
    let settings = SteelDesignSettings::default();
    let (mut m, pieces, combos) = beam(2, true);
    set_of(&mut m, &pieces);
    let r = keystone_solver::analyze(&m).unwrap();
    let src = combos[1];
    let (fr, _) = steel_frame_result(&m, pieces[0], &r, src, EnvelopeSide::Max).unwrap();
    let mid = fr
        .stations
        .iter()
        .position(|&x| (x - 4.0).abs() < 1e-9)
        .unwrap();
    for code in [DesignCode::Aisc360_16, DesignCode::En1993_1_1] {
        let s = SteelDesignSettings {
            code,
            ..settings.clone()
        };
        let t =
            trace_steel_at(&m, pieces[1], &r, src, EnvelopeSide::Max, mid, &s).expect("a record");
        assert!(
            t.title.contains("member set B1") && t.title.contains("x = 4.000 m"),
            "{}",
            t.title
        );
        assert_eq!(t.sections[0].heading, "Member set");
    }
}

/// Section list of I-shapes, light to heavy.
fn add_list(m: &mut Model) -> (SectionListId, Vec<SectionId>) {
    let steel = m.materials.find("STEEL").unwrap();
    let shapes = [
        (0.30, 0.150, 0.0107, 0.0071),
        (0.36, 0.170, 0.0127, 0.0080),
        (0.40, 0.180, 0.0135, 0.0086),
        (0.45, 0.190, 0.0146, 0.0094),
        (0.50, 0.200, 0.0160, 0.0102),
    ];
    let ids: Vec<SectionId> = shapes
        .iter()
        .enumerate()
        .map(|(k, &(d, b, tf, tw))| {
            let shape = SectionShape::ISection {
                depth: d,
                flange_width: b,
                flange_thickness: tf,
                web_thickness: tw,
                root_radius: 0.0,
            };
            m.sections
                .insert(FrameSection::new(format!("I{k}"), steel, shape))
        })
        .collect();
    let list = m.section_lists.insert(SectionList {
        name: "BEAMS".into(),
        sections: ids.clone(),
    });
    (list, ids)
}

#[test]
fn optimisation_gives_a_set_one_section_and_matches_the_single_frame() {
    let settings = SteelDesignSettings::default();
    let (mut single, f, combos) = beam(1, false);
    let (list, ids) = add_list(&mut single);
    single.frames[f[0]].section = *ids.last().unwrap();
    single.frames[f[0]].auto_select = Some(list);
    let reference =
        optimize_steel(&single, &settings, &combos, &OptimizeOptions::default()).unwrap();
    assert!(reference.converged());
    let expected = reference.model.frames[f[0]].section;

    let (mut m, pieces, combos) = beam(3, true);
    let (list, ids) = add_list(&mut m);
    for &p in &pieces {
        m.frames[p].section = *ids.last().unwrap();
    }
    // Only one piece has the list: the set takes it for all its frames.
    m.frames[pieces[1]].auto_select = Some(list);
    set_of(&mut m, &pieces);
    let report = optimize_steel(&m, &settings, &combos, &OptimizeOptions::default()).unwrap();
    assert!(report.converged(), "{report:#?}");
    let picked: BTreeSet<&str> = pieces
        .iter()
        .map(|&p| {
            report
                .model
                .sections
                .name_of(report.model.frames[p].section)
        })
        .collect();
    assert_eq!(picked, BTreeSet::from([single.sections.name_of(expected)]));
    assert_eq!(report.members.len(), 3);
    assert!(
        report
            .members
            .iter()
            .all(|o| close(o.ratio, reference.final_max_ratio))
    );
    // The final analysis belongs to the chosen sections: nothing differs.
    let results = report.results.as_ref().expect("final analysis");
    let cmp = compare_sections(
        &report.model,
        &settings,
        &combos,
        results,
        &OptimizeOptions::default(),
    )
    .unwrap();
    assert!(cmp.matches(), "{cmp:#?}");
    assert_eq!(cmp.members, 3);
}

#[test]
fn comparison_lists_design_sections_that_differ_from_the_analysis() {
    let settings = SteelDesignSettings::default();
    let (mut m, f, combos) = beam(1, false);
    let (list, ids) = add_list(&mut m);
    m.frames[f[0]].section = *ids.last().unwrap();
    m.frames[f[0]].auto_select = Some(list);
    let r = keystone_solver::analyze(&m).unwrap();
    let cmp = compare_sections(&m, &settings, &combos, &r, &OptimizeOptions::default()).unwrap();
    assert_eq!(cmp.members, 1);
    assert_eq!(
        cmp.differences.len(),
        1,
        "the heaviest section is not the lightest passing one"
    );
    let d = &cmp.differences[0];
    assert_eq!((d.frame, d.from), (f[0], *ids.last().unwrap()));
    assert_ne!(d.to, d.from);
    // One design pass (no re-analysis) applies exactly these sections.
    let one = optimize_steel(
        &m,
        &settings,
        &combos,
        &OptimizeOptions {
            max_iterations: 1,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(one.model.frames[f[0]].section, d.to);
}
