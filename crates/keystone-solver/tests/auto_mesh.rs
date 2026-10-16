//! Analysis-time meshing of frame objects (`AnalysisOptions::auto_mesh_frames`).
//!
//! A frame object that passes through joints used by other elements, supports
//! or loads is split internally at those joints for the analysis. These tests
//! check that this gives the same answers as modelling the member as separate
//! frames, while results stay reported per object.

use keystone_core::*;
use keystone_solver::*;

mod parity;
use parity::analyze;
use std::collections::BTreeMap;

fn static_of(r: &AnalysisResults, case: CaseId) -> &StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s,
        _ => panic!("not a static case"),
    }
}

fn assert_close(a: f64, b: f64, scale: f64, rel: f64, what: &str) {
    let err = (a - b).abs() / scale.max(1e-300);
    assert!(err <= rel, "{what}: {a:.9e} vs {b:.9e} (rel err {err:.2e})");
}

fn max_abs<'a>(values: impl IntoIterator<Item = &'a f64>) -> f64 {
    values.into_iter().fold(0.0f64, |m, v| m.max(v.abs()))
}

/// Compares two joint maps value by value, each DOF scaled by the largest value
/// of that DOF in `a`.
fn compare_joint_maps(
    a: &BTreeMap<JointId, [f64; 6]>,
    b: &BTreeMap<JointId, [f64; 6]>,
    rel: f64,
    what: &str,
) {
    assert_eq!(a.len(), b.len(), "{what}: joint count");
    for d in 0..6 {
        let scale = max_abs(a.values().map(|v| &v[d]));
        for (j, va) in a {
            assert_close(
                va[d],
                b[j][d],
                scale,
                rel,
                &format!("{what} joint {j:?} dof {d}"),
            );
        }
    }
}

/// Compares an object's result with the results of the separate frames that
/// model the same member (`pieces`: object position of each frame's joint i and
/// its result, ordered along the member). Every object station that is also a
/// station of a piece is compared; at a joint between pieces the object reports
/// the value at the start of the following piece. Returns the number of stations
/// compared.
fn compare_object_with_pieces(
    object: &FrameResult,
    pieces: &[(f64, &FrameResult)],
    rel: f64,
    what: &str,
) -> usize {
    let force_scale: [f64; 6] =
        std::array::from_fn(|c| max_abs(object.forces.iter().map(|f| &f[c])));
    let defl_scale = max_abs(object.deflections.iter().flatten());
    let mut compared = 0;
    for (k, &x) in object.stations.iter().enumerate() {
        // The last piece with a station at x (the following piece at a joint).
        let hit = pieces.iter().rev().find_map(|(x0, r)| {
            r.stations
                .iter()
                .position(|&s| (x0 + s - x).abs() <= 1e-9)
                .map(|i| (r, i))
        });
        let Some((r, i)) = hit else { continue };
        for c in 0..6 {
            assert_close(
                object.forces[k][c],
                r.forces[i][c],
                force_scale[c],
                rel,
                &format!("{what}: force {c} at x = {x}"),
            );
        }
        for c in 0..3 {
            assert_close(
                object.deflections[k][c],
                r.deflections[i][c],
                defl_scale,
                rel,
                &format!("{what}: deflection {c} at x = {x}"),
            );
        }
        compared += 1;
    }
    compared
}

fn assert_increasing(stations: &[f64], length: f64) {
    assert!(
        stations[0].abs() < 1e-12 && (stations[stations.len() - 1] - length).abs() < 1e-9,
        "{stations:?}"
    );
    assert!(
        stations.windows(2).all(|w| w[1] > w[0]),
        "stations must increase: {stations:?}"
    );
}

fn has_station(stations: &[f64], x: f64) -> bool {
    stations.iter().any(|&s| (s - x).abs() < 1e-9)
}

/// Splits every frame of `m` at every joint lying on it: the explicit
/// "separate frames" model of the same structure.
fn split_everything(m: &Model) -> Model {
    let mut s = m.clone();
    let joints: Vec<JointId> = s.joints.ids().collect();
    for j in joints {
        edit::mesh::split_frames_at_joint(&mut s, j);
    }
    s
}

/// The frames of `split` that make up member `a`→`b`, with the object position
/// of their joint i, ordered along the member.
fn pieces_along<'r>(
    split: &Model,
    results: &'r StaticResult,
    a: [f64; 3],
    b: [f64; 3],
) -> Vec<(f64, &'r FrameResult)> {
    let len = distance(a, b);
    let dir = [
        (b[0] - a[0]) / len,
        (b[1] - a[1]) / len,
        (b[2] - a[2]) / len,
    ];
    let mut out: Vec<(f64, &FrameResult)> = split
        .frames
        .ids()
        .filter_map(|f| {
            let (p, q) = split.frame_endpoints(f);
            let along = |x: [f64; 3]| (0..3).map(|k| (x[k] - a[k]) * dir[k]).sum::<f64>();
            let off = |x: [f64; 3]| {
                let t = along(x);
                distance(x, [a[0] + dir[0] * t, a[1] + dir[1] * t, a[2] + dir[2] * t])
            };
            let (tp, tq) = (along(p), along(q));
            (off(p) < 1e-9 && off(q) < 1e-9 && tp >= -1e-9 && tq <= len + 1e-9 && tq > tp)
                .then(|| (tp, &results.frames[&f]))
        })
        .collect();
    out.sort_by(|x, y| x.0.total_cmp(&y.0));
    out
}

fn steel_beam(m: &mut Model) -> SectionId {
    let mat = m.materials.insert(Material::steel("S", 345e6, 450e6));
    m.sections.insert(FrameSection::new(
        "W",
        mat,
        SectionShape::ISection {
            depth: 0.45,
            flange_width: 0.2,
            flange_thickness: 0.015,
            web_thickness: 0.009,
            root_radius: 0.0,
        },
    ))
}

// ---- (a) continuous beam as one frame ------------------------------------------------

#[test]
fn continuous_beam_as_one_frame_matches_separate_frames() {
    // Spans 4, 8 and 12 m; the beam is ONE frame and the interior supports are
    // joints lying on it.
    let mut m = Model::new("one frame");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    m.options.output_stations = 25;
    let sec = steel_beam(&mut m);
    let xs = [0.0, 4.0, 12.0, 24.0];
    let joints: Vec<JointId> = xs.iter().map(|&x| m.add_joint([x, 0.0, 0.0])).collect();
    m.joints[joints[0]].restraint = restraint::PINNED;
    for &j in &joints[1..] {
        m.joints[j].restraint = restraint::ROLLER_Z;
    }
    let beam = m.add_frame(joints[0], joints[3], sec);
    let (p, case) = m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
    m.add_frame_load(
        p,
        beam,
        FrameLoadKind::uniform(LoadDirection::Gravity, 10e3),
    );
    m.add_frame_load(
        p,
        beam,
        FrameLoadKind::Point {
            direction: LoadDirection::Gravity,
            at: 0.3,
            value: 25e3,
        },
    );
    m.add_frame_load(
        p,
        beam,
        FrameLoadKind::Distributed {
            direction: LoadDirection::Gravity,
            start: 0.55,
            end: 0.9,
            value_start: 4e3,
            value_end: 12e3,
        },
    );
    let split = split_everything(&m);
    assert_eq!(m.frames.len(), 1);
    assert_eq!(split.frames.len(), 3);

    let r1 = analyze(&m).unwrap();
    let r3 = analyze(&split).unwrap();
    assert_eq!(r1.stats.frames, 1, "results and counts stay per object");
    assert_eq!(r1.stats.frame_elements, 3);
    let (s1, s3) = (static_of(&r1, case), static_of(&r3, case));
    assert_eq!(s1.frames.len(), 1);

    compare_joint_maps(&s1.reactions, &s3.reactions, 1e-9, "reactions");
    compare_joint_maps(&s1.displacements, &s3.displacements, 1e-9, "displacements");
    for d in 0..6 {
        assert_close(
            s1.base_reaction[d],
            s3.base_reaction[d],
            max_abs(&s3.base_reaction),
            1e-9,
            "base reaction",
        );
    }
    // Every support carries load, so the beam is really continuous over them.
    for &j in &joints {
        assert!(
            s1.reactions[&j][2] > 1e3,
            "support at {:?}",
            m.joints[j].position
        );
    }

    let obj = &s1.frames[&beam];
    assert_increasing(&obj.stations, 24.0);
    for x in [4.0, 12.0, 7.2, 13.2, 21.6] {
        assert!(has_station(&obj.stations, x), "station at {x}");
    }
    let pieces = pieces_along(&split, s3, [0.0; 3], [24.0, 0.0, 0.0]);
    assert_eq!(pieces.len(), 3);
    let compared = compare_object_with_pieces(obj, &pieces, 1e-9, "continuous beam");
    assert_eq!(
        compared,
        obj.stations.len(),
        "every object station is a station of the split model"
    );
    // Hogging moment over the interior supports (continuity).
    let k = obj
        .stations
        .iter()
        .position(|&x| (x - 12.0).abs() < 1e-9)
        .unwrap();
    assert!(
        obj.forces[k][5] < -1e4,
        "M3 over the support: {}",
        obj.forces[k][5]
    );
}

// ---- (b) slab on whole edge beams ----------------------------------------------------

/// One 6 m × 5 m bay at z = 3 m on four columns with edge beams and a slab,
/// divided 4 × 4. `split_frames` selects the old behaviour (beams split into
/// separate frames at the mesh joints).
fn slab_bay(split_frames: bool) -> (Model, CaseId, CaseId, FrameId) {
    let mut m = Model::new("slab bay");
    let conc = m.materials.insert(Material::concrete("C", 30e6));
    let beam = m.sections.insert(FrameSection::new(
        "B",
        conc,
        SectionShape::Rectangle {
            depth: 0.6,
            width: 0.3,
        },
    ));
    let col = m.sections.insert(FrameSection::new(
        "COL",
        conc,
        SectionShape::Rectangle {
            depth: 0.4,
            width: 0.4,
        },
    ));
    let slab = m
        .shell_sections
        .insert(ShellSection::new("SLAB", conc, ShellKind::Shell, 0.2));
    let corners = [
        [0.0, 0.0, 3.0],
        [6.0, 0.0, 3.0],
        [6.0, 5.0, 3.0],
        [0.0, 5.0, 3.0],
    ];
    let top: Vec<JointId> = corners.iter().map(|&p| m.add_joint(p)).collect();
    let mut beams = Vec::new();
    for k in 0..4 {
        beams.push(m.add_frame(top[k], top[(k + 1) % 4], beam));
        let b = m.add_joint([corners[k][0], corners[k][1], 0.0]);
        m.joints[b].restraint = restraint::FIXED;
        m.add_frame(b, top[k], col);
    }
    let a = m.add_area(top.clone(), slab);
    let (dead, dead_case) = m.add_pattern_with_case("DEAD", PatternType::Dead, 1.0);
    let (live, live_case) = m.add_pattern_with_case("LIVE", PatternType::Live, 0.0);
    m.add_area_load(
        dead,
        a,
        AreaLoadKind::Uniform {
            direction: LoadDirection::Gravity,
            value: 1.5e3,
        },
    );
    m.add_area_load(
        live,
        a,
        AreaLoadKind::Uniform {
            direction: LoadDirection::Gravity,
            value: 5.0e3,
        },
    );
    // A wall line load on the first beam and a partial load on the second.
    m.add_frame_load(
        dead,
        beams[0],
        FrameLoadKind::uniform(LoadDirection::Gravity, 8e3),
    );
    m.add_frame_load(
        live,
        beams[1],
        FrameLoadKind::Distributed {
            direction: LoadDirection::Gravity,
            start: 0.1,
            end: 0.6,
            value_start: 2e3,
            value_end: 6e3,
        },
    );
    edit::mesh::divide_area_with(&mut m, a, 4, 4, split_frames);
    (m, dead_case, live_case, beams[0])
}

#[test]
fn slab_on_whole_edge_beams_matches_split_beams() {
    let (whole, dead, live, beam) = slab_bay(false);
    let (old, _, _, _) = slab_bay(true);
    assert_eq!(whole.frames.len(), 8, "beams stay one object each");
    assert_eq!(old.frames.len(), 4 * 4 + 4);
    let rw = analyze(&whole).unwrap();
    let ro = analyze(&old).unwrap();
    assert_eq!(rw.stats.frames, 8);
    assert_eq!(rw.stats.frame_elements, 20);
    for case in [dead, live] {
        let (sw, so) = (static_of(&rw, case), static_of(&ro, case));
        let scale = max_abs(&so.base_reaction);
        for d in 0..6 {
            assert_close(
                sw.base_reaction[d],
                so.base_reaction[d],
                scale,
                1e-9,
                "base reaction",
            );
        }
        compare_joint_maps(&sw.reactions, &so.reactions, 1e-9, "reactions");
        compare_joint_maps(&sw.displacements, &so.displacements, 1e-9, "displacements");

        let obj = &sw.frames[&beam];
        assert_increasing(&obj.stations, 6.0);
        for x in [1.5, 3.0, 4.5] {
            assert!(
                has_station(&obj.stations, x),
                "station at internal joint {x}"
            );
        }
        let pieces = pieces_along(&old, so, [0.0, 0.0, 3.0], [6.0, 0.0, 3.0]);
        assert_eq!(pieces.len(), 4);
        let compared = compare_object_with_pieces(obj, &pieces, 1e-9, "edge beam");
        assert!(compared >= 5, "{compared}");
        // Midspan moment: an internal joint, present in both models.
        let k = obj
            .stations
            .iter()
            .position(|&x| (x - 3.0).abs() < 1e-9)
            .unwrap();
        let mid_old = pieces[2].1.forces[0][5];
        assert_close(
            obj.forces[k][5],
            mid_old,
            mid_old.abs(),
            1e-9,
            "beam midspan M3",
        );
        assert!(obj.forces[k][5].abs() > 1e3);
    }
    let dead_total = 1.5e3 * 30.0 + 8e3 * 6.0;
    let fz = static_of(&rw, dead).base_reaction[2];
    let self_weight = fz - dead_total;
    assert!(self_weight > 0.0, "self weight is included: {fz}");
}

// ---- (c) end releases and partial loads ----------------------------------------------

#[test]
fn releases_offsets_and_partial_loads_on_an_auto_meshed_frame() {
    let mut m = Model::new("released");
    m.options.output_stations = 21;
    let sec = steel_beam(&mut m);
    let j0 = m.add_joint([0.0, 0.0, 0.0]);
    let jm = m.add_joint([4.0, 0.0, 0.0]);
    let j1 = m.add_joint([10.0, 0.0, 0.0]);
    m.joints[j0].restraint = [true, true, true, true, false, false];
    m.joints[jm].restraint = [false, true, true, false, false, false];
    m.joints[j1].restraint = restraint::FIXED;
    let f = m.add_frame(j0, j1, sec);
    m.frames[f].releases.i = [false, false, false, false, true, true];
    m.frames[f].releases.j = [false, false, false, false, false, true];
    m.frames[f].offsets = EndOffsets {
        i: 0.2,
        j: 0.25,
        rigid_factor: 1.0,
    };
    let (p, case) = m.add_pattern_with_case("LOADS", PatternType::Live, 0.0);
    let g = LoadDirection::Gravity;
    m.add_frame_load(
        p,
        f,
        FrameLoadKind::Distributed {
            direction: g,
            start: 0.1,
            end: 0.75,
            value_start: 2e3,
            value_end: 8e3,
        },
    );
    m.add_frame_load(
        p,
        f,
        FrameLoadKind::Point {
            direction: g,
            at: 0.4,
            value: 5e3,
        },
    ); // exactly at the support joint
    m.add_frame_load(
        p,
        f,
        FrameLoadKind::Point {
            direction: g,
            at: 0.85,
            value: 3e3,
        },
    );
    m.add_frame_load(
        p,
        f,
        FrameLoadKind::Point {
            direction: LoadDirection::GlobalY,
            at: 0.25,
            value: 1e3,
        },
    );
    let (t, temp_case) = m.add_pattern_with_case("TEMP", PatternType::Other, 0.0);
    m.add_frame_load(t, f, FrameLoadKind::Temperature { delta: 20.0 });
    let (sw, sw_case) = m.add_pattern_with_case("SW", PatternType::Dead, 1.0);
    let _ = sw;
    let split = split_everything(&m);
    assert_eq!(split.frames.len(), 2);

    let r1 = analyze(&m).unwrap();
    let r2 = analyze(&split).unwrap();
    assert!(r1.warnings.is_empty(), "{:?}", r1.warnings);
    for c in [case, temp_case, sw_case] {
        let (s1, s2) = (static_of(&r1, c), static_of(&r2, c));
        compare_joint_maps(&s1.reactions, &s2.reactions, 1e-9, "reactions");
        compare_joint_maps(&s1.displacements, &s2.displacements, 1e-9, "displacements");
        let obj = &s1.frames[&f];
        assert_increasing(&obj.stations, 10.0);
        let pieces = pieces_along(&split, s2, [0.0; 3], [10.0, 0.0, 0.0]);
        let compared = compare_object_with_pieces(obj, &pieces, 1e-9, "released beam");
        assert!(compared >= 8, "{compared}");
    }

    // Loads are conserved: the reactions balance them.
    let s = static_of(&r1, case);
    let total_gravity = 0.5 * (2e3 + 8e3) * 6.5 + 5e3 + 3e3;
    assert_close(
        s.base_reaction[2],
        total_gravity,
        total_gravity,
        1e-9,
        "vertical equilibrium",
    );
    assert_close(s.base_reaction[1], -1e3, 1e3, 1e-9, "lateral equilibrium");
    let temp = static_of(&r1, temp_case);
    assert!(temp.base_reaction[0].abs() < 1e-6 * max_abs(temp.reactions.values().map(|r| &r[0])));
    assert!(
        temp.reactions[&j0][0].abs() > 1e3,
        "restrained thermal expansion"
    );

    // Releases act at the object's ends only.
    let obj = &s.frames[&f];
    let at = |x: f64| {
        obj.stations
            .iter()
            .position(|&s| (s - x).abs() < 1e-9)
            .unwrap()
    };
    let m3_scale = max_abs(obj.forces.iter().map(|v| &v[5]));
    let m2_scale = max_abs(obj.forces.iter().map(|v| &v[4]));
    assert!(
        obj.forces[at(0.2)][5].abs() < 1e-9 * m3_scale,
        "M3 released at end i"
    );
    assert!(
        obj.forces[at(0.2)][4].abs() < 1e-9 * m2_scale,
        "M2 released at end i"
    );
    assert!(
        obj.forces[at(9.75)][5].abs() < 1e-9 * m3_scale,
        "M3 released at end j"
    );
    assert!(
        obj.forces[at(9.75)][4].abs() > 1e-3 * m2_scale,
        "M2 not released at end j"
    );
    assert!(
        obj.forces[at(4.0)][5].abs() > 0.05 * m3_scale,
        "continuous over the interior support"
    );
}

// ---- (d) modal, response spectrum and time history -----------------------------------

#[test]
fn dynamics_agree_with_explicitly_split_model() {
    let mut m = templates::slab_building(2, 6.0, 2, 5.0, 2, 3.5, 3);
    let modal = m.cases.find("MODAL").unwrap();
    let dead = m.patterns.find("DEAD").unwrap();
    let pulse = m.time_functions.insert(TimeFunction {
        name: "PULSE".into(),
        kind: TimeFunctionKind::Sine {
            period: 0.5,
            amplitude: 1.0,
            cycles: 2.0,
        },
    });
    let thm = m.cases.insert(LoadCase {
        name: "THX".into(),
        kind: LoadCaseKind::LinearTimeHistory {
            method: TimeHistoryMethod::ModalSuperposition {
                modal_case: modal,
                damping: 0.05,
            },
            loads: vec![TimeHistoryLoad {
                source: TimeHistorySource::GroundAcceleration { direction: 0 },
                function: pulse,
                scale: 2.0,
            }],
            steps: 60,
            dt: 0.02,
        },
    });
    let thd = m.cases.insert(LoadCase {
        name: "THD".into(),
        kind: LoadCaseKind::LinearTimeHistory {
            method: TimeHistoryMethod::DirectIntegration {
                damping: RayleighDamping::default(),
                gamma: 0.5,
                beta: 0.25,
                alpha: 0.0,
            },
            loads: vec![TimeHistoryLoad {
                source: TimeHistorySource::Pattern(dead),
                function: pulse,
                scale: 1.0,
            }],
            steps: 40,
            dt: 0.02,
        },
    });
    let split = split_everything(&m);
    assert!(split.frames.len() > m.frames.len());
    let ra = analyze(&m).unwrap();
    let rs = analyze(&split).unwrap();
    assert_eq!(ra.stats.frame_elements, split.frames.len());
    assert_eq!(ra.stats.equations, rs.stats.equations);

    let (ma, ms) = (ra.modal(modal).unwrap(), rs.modal(modal).unwrap());
    assert_eq!(ma.modes.len(), ms.modes.len());
    for d in 0..6 {
        assert_close(
            ma.total_mass[d],
            ms.total_mass[d],
            ms.total_mass[d].abs(),
            1e-9,
            "total mass",
        );
    }
    for (a, b) in ma.modes.iter().zip(&ms.modes) {
        assert_close(a.period, b.period, b.period, 1e-8, "period");
        for d in 0..6 {
            assert_close(a.mass_ratio[d], b.mass_ratio[d], 1.0, 1e-7, "mass ratio");
        }
    }
    for name in ["RSX", "RSY"] {
        let id = m.cases.find(name).unwrap();
        let (a, b) = (ra.spectrum(id).unwrap(), rs.spectrum(id).unwrap());
        let scale = max_abs(&b.max.base_reaction);
        for d in 0..6 {
            assert_close(
                a.max.base_reaction[d],
                b.max.base_reaction[d],
                scale,
                1e-7,
                name,
            );
        }
        compare_joint_maps(&a.max.displacements, &b.max.displacements, 1e-7, name);
    }
    for id in [thm, thd] {
        let (a, b) = (ra.time_history(id).unwrap(), rs.time_history(id).unwrap());
        assert_eq!(a.base_reaction_history.len(), b.base_reaction_history.len());
        for d in 0..6 {
            let scale = max_abs(b.base_reaction_history.iter().map(|r| &r[d]));
            for (x, y) in a.base_reaction_history.iter().zip(&b.base_reaction_history) {
                assert_close(
                    x[d],
                    y[d],
                    scale.max(1.0),
                    1e-7,
                    "time history base reaction",
                );
            }
        }
    }
    let dead_case = m.cases.find("DEAD").unwrap();
    let (a, b) = (static_of(&ra, dead_case), static_of(&rs, dead_case));
    assert_close(
        a.base_reaction[2],
        b.base_reaction[2],
        b.base_reaction[2],
        1e-9,
        "DEAD base reaction",
    );
}

// ---- (e) the option off --------------------------------------------------------------

/// With `auto_mesh_frames` off, frame objects are analysed as single elements
/// connected only at their end joints (the behaviour before analysis-time
/// meshing). A beam under a meshed slab then floats free of the slab's edge
/// joints, so the slab edge spans between columns on its own. The option exists
/// to reproduce such older results, or to model deliberately unconnected
/// members.
#[test]
fn turning_auto_meshing_off_restores_unconnected_frames() {
    let (mut whole, _, live, beam) = slab_bay(false);
    let connected = analyze(&whole).unwrap();
    whole.options.auto_mesh_frames = false;
    let floating = analyze(&whole).unwrap();
    assert_eq!(floating.stats.frame_elements, floating.stats.frames);
    let (sc, sf) = (static_of(&connected, live), static_of(&floating, live));
    // Equilibrium holds either way...
    assert_close(
        sf.base_reaction[2],
        sc.base_reaction[2],
        sc.base_reaction[2],
        1e-9,
        "total load",
    );
    // ...but the beam no longer carries the slab edge: its midspan moment and the
    // slab edge deflection change a lot.
    let mid = |s: &StaticResult| {
        let fr = &s.frames[&beam];
        let k = fr
            .stations
            .iter()
            .position(|&x| (x - 3.0).abs() < 1e-9)
            .unwrap();
        fr.forces[k][5]
    };
    assert!(
        (mid(sf) - mid(sc)).abs() > 0.2 * mid(sc).abs(),
        "{} vs {}",
        mid(sf),
        mid(sc)
    );
    let edge = whole.joint_at([3.0, 0.0, 3.0], 1e-9).unwrap();
    let (uc, uf) = (sc.displacements[&edge][2], sf.displacements[&edge][2]);
    assert!(
        uf < 1.5 * uc,
        "slab edge deflects more without the beam: {uf} vs {uc}"
    );
    // The unconnected beam reports its usual evenly spaced stations.
    assert_eq!(
        sf.frames[&beam].stations.len(),
        whole.options.output_stations
    );
}
