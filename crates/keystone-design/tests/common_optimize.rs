//! Auto-select section lists and iterative steel optimisation.

use keystone_core::*;
use keystone_design::common::optimize::check_ratio;
use keystone_design::*;

/// (name, depth, flange width, flange thickness, web thickness), light to heavy.
const I_SHAPES: [(&str, f64, f64, f64, f64); 5] = [
    ("I300x150", 0.30, 0.150, 0.0107, 0.0071),
    ("I360x170", 0.36, 0.170, 0.0127, 0.0080),
    ("I400x180", 0.40, 0.180, 0.0135, 0.0086),
    ("I450x190", 0.45, 0.190, 0.0146, 0.0094),
    ("I500x200", 0.50, 0.200, 0.0160, 0.0102),
];

fn add_list(m: &mut Model, name: &str) -> (SectionListId, Vec<SectionId>) {
    let steel = m.materials.find("STEEL").unwrap();
    // Inserted heavy to light: the optimiser must sort by weight itself.
    let mut ids: Vec<SectionId> = I_SHAPES
        .iter()
        .rev()
        .map(|&(n, d, b, tf, tw)| {
            let shape = SectionShape::ISection {
                depth: d,
                flange_width: b,
                flange_thickness: tf,
                web_thickness: tw,
                root_radius: 0.0,
            };
            m.sections
                .insert(FrameSection::new(format!("{name}-{n}"), steel, shape))
        })
        .collect();
    let list = m.section_lists.insert(SectionList {
        name: name.into(),
        sections: ids.clone(),
    });
    ids.reverse();
    (list, ids)
}

/// Simply supported 8 m beam, braced at third points, self-weight on.
fn beam() -> (
    Model,
    FrameId,
    SectionListId,
    Vec<SectionId>,
    Vec<ResultSource>,
) {
    let mut m = templates::continuous_beam(&[8.0]);
    // The fixed combinations of the templates before T-E (see legacy_test_combinations).
    templates::legacy_test_combinations(&mut m);
    let (list, ids) = add_list(&mut m, "BEAMS");
    let f = m.frames.first_id().unwrap();
    m.frames[f].section = *ids.last().unwrap();
    m.frames[f].auto_select = Some(list);
    let combo = m.combos.find("ENVELOPE").unwrap();
    (m, f, list, ids, vec![ResultSource::Combo(combo)])
}

fn aisc() -> SteelDesignSettings {
    let mut s = SteelDesignSettings::default();
    s.defaults.unbraced_length_ratio_ltb = 1.0 / 3.0;
    s
}

fn ec3() -> SteelDesignSettings {
    let mut s = SteelDesignSettings {
        code: DesignCode::En1993_1_1,
        ..Default::default()
    };
    s.ec3.defaults.unbraced_length_ratio_ltb = 1.0 / 3.0;
    s
}

/// Lightest candidate that passes with its own analysis (one analysis per candidate).
fn brute_force(
    m: &Model,
    f: FrameId,
    ids: &[SectionId],
    combos: &[ResultSource],
    s: &SteelDesignSettings,
) -> (SectionId, Vec<f64>) {
    let ratios: Vec<f64> = ids
        .iter()
        .map(|&sec| {
            let mut t = m.clone();
            t.frames[f].section = sec;
            let r = keystone_solver::analyze(&t).unwrap();
            check_ratio(&t, f, &r, combos, s).1
        })
        .collect();
    let k = ratios
        .iter()
        .position(|&r| r <= 1.0)
        .expect("some section passes");
    (ids[k], ratios)
}

fn beam_picks_lightest_passing(settings: SteelDesignSettings) {
    let (m, f, _, ids, combos) = beam();
    let (expected, ratios) = brute_force(&m, f, &ids, &combos, &settings);
    let k = ids.iter().position(|&s| s == expected).unwrap();
    assert!(
        k > 0 && k < ids.len() - 1,
        "the test needs a middle section to win: {ratios:?}"
    );
    let report = optimize_steel(&m, &settings, &combos, &OptimizeOptions::default()).unwrap();
    assert!(report.converged(), "{report:#?}");
    assert_eq!(
        report.model.frames[f].section, expected,
        "brute-force ratios {ratios:?}"
    );
    assert_eq!(report.changes.len(), 1);
    assert_eq!(report.changes[0].to, expected);
    assert!(report.failed.is_empty());
    assert!(report.weight_after < report.weight_before);
    let w = |s: SectionId| section_weight_per_length(&m, s).unwrap() * 8.0;
    assert!((report.weight_after - w(expected)).abs() < 1e-6 * w(expected));
    assert!(
        (report.final_max_ratio - ratios[k]).abs() < 1e-9,
        "{} vs {}",
        report.final_max_ratio,
        ratios[k]
    );
    // Starting from the heaviest section, the forces of the first analysis
    // already pick the answer; the second iteration confirms it.
    assert_eq!(report.iterations.len(), 2);
    assert!(report.iterations[1].changes.is_empty());
    eprintln!(
        "ratios {ratios:?}; weight {:.0} N -> {:.0} N",
        report.weight_before, report.weight_after
    );
}

#[test]
fn simply_supported_beam_aisc() {
    beam_picks_lightest_passing(aisc());
}

#[test]
fn simply_supported_beam_ec3() {
    beam_picks_lightest_passing(ec3());
}

#[test]
fn members_without_lists_are_untouched() {
    let mut m = templates::portal_frame_2d(2, 6.0, 2, 3.5);
    // The fixed combinations of the templates before T-E (see legacy_test_combinations).
    templates::legacy_test_combinations(&mut m);
    let (list, _) = add_list(&mut m, "BEAMS");
    let beam = m.sections.find("BEAM").unwrap();
    let beams: Vec<FrameId> = m
        .frames
        .iter()
        .filter(|(_, f)| f.section == beam)
        .map(|(id, _)| id)
        .collect();
    for &b in &beams[..2] {
        m.frames[b].auto_select = Some(list);
    }
    let combo = m.combos.find("ENVELOPE").unwrap();
    let report = optimize_steel(
        &m,
        &aisc(),
        &[ResultSource::Combo(combo)],
        &OptimizeOptions::default(),
    )
    .unwrap();
    assert!(report.converged());
    assert_eq!(report.members.len(), 2);
    for (id, f) in m.frames.iter() {
        if f.auto_select.is_none() {
            assert_eq!(
                report.model.frames[id].section, f.section,
                "frame {} changed",
                f.name
            );
        }
    }
    // Nothing else in the model changes either.
    let mut back = report.model.clone();
    for &b in &beams[..2] {
        back.frames[b].section = m.frames[b].section;
    }
    assert_eq!(back, m);

    // A model without auto-select frames is returned as it is.
    let mut plain = m.clone();
    for &b in &beams[..2] {
        plain.frames[b].auto_select = None;
    }
    let r = optimize_steel(
        &plain,
        &aisc(),
        &[ResultSource::Combo(combo)],
        &OptimizeOptions::default(),
    )
    .unwrap();
    assert_eq!(r.end, OptimizeEnd::NothingToDo);
    assert_eq!(r.model, plain);
}

/// `n` geometrically similar I-sections scaled from `base` by 0.6 .. 1.6.
fn add_family(
    m: &mut Model,
    name: &str,
    n: usize,
    base: [f64; 4],
) -> (SectionListId, Vec<SectionId>) {
    let steel = m.materials.find("STEEL").unwrap();
    let ids: Vec<SectionId> = (0..n)
        .map(|k| {
            let s = 0.6 + 1.0 * k as f64 / (n - 1) as f64;
            let [d, b, tf, tw] = base.map(|v| v * s);
            let shape = SectionShape::ISection {
                depth: d,
                flange_width: b,
                flange_thickness: tf,
                web_thickness: tw,
                root_radius: 0.0,
            };
            m.sections.insert(FrameSection::new(
                format!("{name}{:03}", (d * 1000.0).round()),
                steel,
                shape,
            ))
        })
        .collect();
    let list = m.section_lists.insert(SectionList {
        name: name.into(),
        sections: ids.clone(),
    });
    (list, ids)
}

/// One-bay portal frame with fixed bases, gravity on the beam and a lateral
/// load; columns and beam both auto-select, starting from the heaviest.
fn portal() -> (Model, Vec<ResultSource>) {
    let mut m = templates::portal_frame_2d(1, 8.0, 1, 4.0);
    // The fixed combinations of the templates before T-E (see legacy_test_combinations).
    templates::legacy_test_combinations(&mut m);
    let (cols, col_ids) = add_family(&mut m, "C", 12, [0.30, 0.30, 0.019, 0.011]);
    let (beams, beam_ids) = add_family(&mut m, "B", 12, [0.45, 0.19, 0.0146, 0.0094]);
    let col = m.sections.find("COL").unwrap();
    for (_, f) in m.frames.iter_mut() {
        if f.section == col {
            f.section = *col_ids.last().unwrap();
            f.auto_select = Some(cols);
        } else {
            f.section = *beam_ids.last().unwrap();
            f.auto_select = Some(beams);
        }
    }
    let wind = m.patterns.find("WIND").unwrap();
    for l in m.joint_loads.iter_mut() {
        if l.pattern == wind {
            l.values[0] = 60.0e3;
        }
    }
    let c1 = m.combos.find("1.2D+1.6L").unwrap();
    let c2 = m.combos.find("1.2D+1.0W+L").unwrap();
    (m, vec![ResultSource::Combo(c1), ResultSource::Combo(c2)])
}

#[test]
fn portal_frame_converges_after_redistribution() {
    let (m, combos) = portal();
    let settings = aisc();
    let report = optimize_steel(&m, &settings, &combos, &OptimizeOptions::default()).unwrap();
    for it in &report.iterations {
        eprintln!(
            "iteration {}: max ratio {:.3}, weight {:.0} N, changes {:?}",
            it.iteration,
            it.max_ratio,
            it.total_weight,
            it.changes
                .iter()
                .map(|c| format!("{}: {} -> {}", c.frame_name, c.from_name, c.to_name))
                .collect::<Vec<_>>()
        );
    }
    eprintln!(
        "{:?} weight {:.0} -> {:.0} N, notes {:?}",
        report.end, report.weight_before, report.weight_after, report.notes
    );
    assert!(report.converged(), "{:?}", report.notes);
    let changing = report
        .iterations
        .iter()
        .filter(|i| !i.changes.is_empty())
        .count();
    assert!(
        changing >= 2,
        "redistribution should need more than one resizing step"
    );
    assert!(report.failed.is_empty());
    assert!(report.final_max_ratio <= 1.0);
    assert!(report.weight_after < 0.8 * report.weight_before);
    // Converged: with the final forces every member already has the lightest
    // passing section of its list.
    let results = keystone_solver::analyze(&report.model).unwrap();
    for o in &report.members {
        let list = report.model.frames[o.frame].auto_select.unwrap();
        let lightest = sections_by_weight(&report.model, list)
            .into_iter()
            .map(|c| c.0)
            .find(|&s| {
                let mut t = report.model.clone();
                t.frames[o.frame].section = s;
                check_ratio(&t, o.frame, &results, &combos, &settings).1 <= 1.0
            })
            .unwrap();
        assert_eq!(o.section, lightest, "frame {}", o.frame_name);
    }
}

/// Two bars in series along Z carry a load at their common joint: the upper
/// bar (auto-select) in tension, the lower one in compression, sharing the
/// load by axial stiffness. The list holds a stiff but weak, light bar and a
/// slender strong, heavy one. With the stiff bar the upper member attracts
/// most of the load and needs the strong bar; with the strong (flexible) bar it
/// attracts little and the light bar suffices: A -> B -> A.
fn oscillating() -> (Model, FrameId, FrameId, [SectionId; 2], Vec<ResultSource>) {
    let mut m = Model::new("oscillation");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let mut weak = Material::steel("WEAK", 50.0e6, 60.0e6);
    weak.unit_weight = 1_000.0;
    let weak = m.materials.insert(weak);
    let strong = m
        .materials
        .insert(Material::steel("STRONG", 1_000.0e6, 1_200.0e6));
    let steel = m
        .materials
        .insert(Material::steel("STEEL", 345.0e6, 450.0e6));
    let stiff = m.sections.insert(FrameSection::new(
        "STIFF",
        weak,
        SectionShape::Rectangle {
            depth: 0.1,
            width: 0.1,
        },
    ));
    let slim = m.sections.insert(FrameSection::new(
        "SLIM",
        strong,
        SectionShape::Rectangle {
            depth: 0.03,
            width: 0.03,
        },
    ));
    let stub = m.sections.insert(FrameSection::new(
        "STUB",
        steel,
        SectionShape::Rectangle {
            depth: 0.05,
            width: 0.06,
        },
    ));
    let bottom = m.add_joint([0.0, 0.0, 0.0]);
    let mid = m.add_joint([0.0, 0.0, 3.0]);
    let top = m.add_joint([0.0, 0.0, 6.0]);
    m.joints[bottom].restraint = restraint::FIXED;
    m.joints[top].restraint = restraint::FIXED;
    m.joints[mid].restraint = [true, false, false, false, true, false];
    let lower = m.add_frame(bottom, mid, stub);
    let upper = m.add_frame(mid, top, stiff);
    let list = m.section_lists.insert(SectionList {
        name: "BARS".into(),
        sections: vec![slim, stiff],
    });
    m.frames[upper].auto_select = Some(list);
    let (p, case) = m.add_pattern_with_case("DEAD", PatternType::Dead, 0.0);
    m.add_joint_load(p, mid, [0.0, 0.0, -800.0e3, 0.0, 0.0, 0.0]);
    (
        m,
        upper,
        lower,
        [stiff, slim],
        vec![ResultSource::Case(case)],
    )
}

#[test]
fn oscillation_is_detected() {
    let (m, upper, lower, [stiff, slim], combos) = oscillating();
    assert!(
        section_weight_per_length(&m, stiff).unwrap()
            < section_weight_per_length(&m, slim).unwrap()
    );
    for settings in [aisc(), ec3()] {
        let report = optimize_steel(&m, &settings, &combos, &OptimizeOptions::default()).unwrap();
        let path: Vec<Vec<&str>> = report
            .iterations
            .iter()
            .map(|i| i.changes.iter().map(|c| c.to_name.as_str()).collect())
            .collect();
        assert_eq!(path, [["SLIM"], ["STIFF"]], "{:?}", settings.code);
        assert_eq!(report.end, OptimizeEnd::Oscillation);
        assert!(
            report.notes.iter().any(|n| n.contains("oscillate")),
            "{:?}",
            report.notes
        );
        // The heavier (strong) bar is kept, and it passes.
        assert_eq!(report.model.frames[upper].section, slim);
        assert!(report.failed.is_empty(), "{report:#?}");
        assert_eq!(report.model.frames[lower].section, m.frames[lower].section);
        assert!(report.final_max_ratio <= 1.0);
    }
}

#[test]
fn members_without_a_passing_section_keep_the_heaviest() {
    let (mut m, f, list, ids, combos) = beam();
    // Only the two lightest shapes: neither carries the load.
    m.section_lists[list]
        .sections
        .retain(|s| ids[..2].contains(s));
    m.frames[f].section = ids[0];
    let dead = m.patterns.find("DEAD").unwrap();
    m.add_frame_load(
        dead,
        f,
        FrameLoadKind::uniform(LoadDirection::Gravity, 40.0e3),
    );
    let report = optimize_steel(&m, &aisc(), &combos, &OptimizeOptions::default()).unwrap();
    assert_eq!(report.model.frames[f].section, ids[1]);
    assert_eq!(report.failed, vec![f]);
    assert_eq!(report.iterations[0].no_passing, vec![f]);
    assert!(!report.members[0].passes && report.members[0].ratio > 1.0);
    assert!(
        report
            .notes
            .iter()
            .any(|n| n.contains("no passing section"))
    );
}

#[test]
fn group_by_list_gives_one_section_per_list() {
    // Two simply supported spans of 4 m and 10 m (moment hinge over the middle support).
    let mut m = templates::continuous_beam(&[4.0, 10.0]);
    // The fixed combinations of the templates before T-E (see legacy_test_combinations).
    templates::legacy_test_combinations(&mut m);
    let (list, ids) = add_list(&mut m, "BEAMS");
    let frames: Vec<FrameId> = m.frames.ids().collect();
    m.frames[frames[0]].releases.j[4] = true;
    m.frames[frames[0]].releases.j[5] = true;
    for &f in &frames {
        m.frames[f].section = ids[4];
        m.frames[f].auto_select = Some(list);
    }
    let combos = vec![ResultSource::Combo(m.combos.find("ENVELOPE").unwrap())];
    let single = optimize_steel(&m, &aisc(), &combos, &OptimizeOptions::default()).unwrap();
    let a = single.model.frames[frames[0]].section;
    let b = single.model.frames[frames[1]].section;
    assert_ne!(a, b, "the spans differ, so per-member sizes should too");
    let grouped = optimize_steel(
        &m,
        &aisc(),
        &combos,
        &OptimizeOptions {
            group_by_list: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(grouped.converged());
    let g = grouped.model.frames[frames[0]].section;
    assert_eq!(grouped.model.frames[frames[1]].section, g);
    let w = |s| section_weight_per_length(&m, s).unwrap();
    assert!(w(g) >= w(a).max(w(b)) - 1e-9);
    assert!(grouped.failed.is_empty());
}

#[test]
fn runs_are_deterministic_and_validate_input() {
    let (m, combos) = portal();
    let a = optimize_steel(&m, &aisc(), &combos, &OptimizeOptions::default()).unwrap();
    let b = optimize_steel(&m, &aisc(), &combos, &OptimizeOptions::default()).unwrap();
    assert_eq!(a, b);
    assert!(optimize_steel(&m, &aisc(), &[], &OptimizeOptions::default()).is_err());
    let limited = optimize_steel(
        &m,
        &aisc(),
        &combos,
        &OptimizeOptions {
            max_iterations: 1,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(limited.end, OptimizeEnd::IterationLimit);
    assert_eq!(limited.iterations.len(), 1);
    // Progress is reported per iteration and can stop the run.
    let mut seen = Vec::new();
    let r = optimize_steel_with_progress(&m, &aisc(), &combos, &OptimizeOptions::default(), |s| {
        seen.push(s.iteration);
        false
    })
    .unwrap();
    assert_eq!((seen, r.end), (vec![1], OptimizeEnd::Cancelled));
}
