//! Storeys and section cuts through the session: commands keep the results,
//! storey shears equal the seismic storey forces above, drifts equal the drift
//! check, centres of mass and rigidity against hand calculations.

use keystone_core::model::storeys::StoreySource;
use keystone_core::seismic::*;
use keystone_core::*;
use keystone_design::common::serviceability::drift::{DriftParams, check_storey_drift};
use keystone_session::Session;
use std::path::PathBuf;

fn building() -> Session {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../verification/building.ksm");
    Session::open(path).unwrap()
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol, "{what}: {a} vs {b}");
}

#[test]
fn storey_and_cut_commands_keep_the_results() {
    let mut s = building();
    s.analyze().unwrap();
    let (changed, g) = s.generate_storeys(&StoreySource::GridZ, None).unwrap();
    assert_eq!(g.storeys.len(), 5);
    let changed = changed.unwrap();
    assert!(!changed.results_cleared, "storeys do not change the analysis");
    assert!(s.results.is_some() && s.dirty);
    // Same storeys again: no undo step.
    assert!(s.generate_storeys(&StoreySource::GridZ, None).unwrap().0.is_none());
    let cut = SectionCut::horizontal(s.next_section_cut_name(), 3.5);
    assert!(!s.add_section_cut(cut.clone()).unwrap().unwrap().results_cleared);
    assert!(s.add_section_cut(cut).unwrap_err().0.contains("exists already"));
    let cuts = s.section_cut_results().unwrap();
    assert_eq!(cuts.len(), 1);
    assert!(cuts[0].geometry.is_ok());
    // Undo of a cut keeps the results; an analysis change clears them.
    assert!(!s.undo().unwrap().results_cleared);
    assert!(s.results.is_some());
    let id = s.model.joints.first_id().unwrap();
    s.edit("move", |m| m.joints[id].position[0] += 0.1);
    assert!(s.results.is_none());
    assert!(s.set_storeys(vec![Storey::new("A", 3.0, 0.0)]).is_err());
}

#[test]
fn storey_results_against_seismic_forces_and_the_drift_check() {
    let mut s = building();
    let p = Asce7Elf { system: Asce7PeriodSystem::SteelMomentFrame, ..Default::default() };
    let mut def = SeismicLoads::new(SeismicCode::Asce7_22(p));
    def.torsion = TorsionMode::None;
    let generated = s.generate_seismic_loads(&def).unwrap();
    s.generate_storeys(&StoreySource::GridZ, None).unwrap();
    s.analyze().unwrap();
    let res = s.storey_results().unwrap();
    assert_eq!(res.storeys.len(), 5);
    let x = generated.outcome.direction(keystone_loads::seismic::Direction::X).unwrap();
    let eqx = s.model.cases.find("EQX").unwrap();
    let src = ResultSource::Case(eqx);
    let rows = res.rows_of(src, "");
    assert_eq!(rows.len(), 5);
    for (k, row) in rows.iter().enumerate() {
        // Storey shear: the seismic forces at and above the storey.
        let expected: f64 = x.forces[k..].iter().map(|f| f.force).sum();
        let v = row.shear.unwrap();
        eprintln!("{}: Vx = {:.1} N (forces above {:.1}), drift {:.3e} m", res.storeys[k].name, v[0], expected, row.drift[0].unwrap().max);
        close(v[0], expected, 1e-6 * x.base_shear, "storey shear");
        close(v[1], 0.0, 1e-6 * x.base_shear, "no Y shear");
        assert!(row.stiffness[0].unwrap() > 0.0);
    }
    // Storey masses: the seismic weights.
    for (k, st) in res.storeys.iter().enumerate() {
        close(st.mass[0] * GRAVITY, x.forces[k].weight, 1e-9 * x.weight, "storey weight");
    }
    // Drifts: exactly the drift check's (unamplified wind criterion), for every source and side.
    let results = s.results.clone().unwrap();
    let sources: Vec<ResultSource> = keystone_solver::post::section_cuts::result_sources(&s.model, &results);
    let chk = check_storey_drift(&s.model, &results, &sources, &DriftParams { criterion: keystone_design::common::serviceability::drift::DriftCriterion::Wind { limit_divisor: 1.0 }, levels: None, tolerance: None });
    assert_eq!(chk.storeys.len(), res.rows.len());
    for (d, row) in chk.storeys.iter().zip(&res.rows) {
        assert_eq!(d.source, row.source);
        assert_eq!(d.name, res.storeys[row.storey].name);
        for (dir, ours) in [(&d.x, row.drift[0]), (&d.y, row.drift[1])] {
            match (dir, ours) {
                (Some(a), Some(b)) => {
                    assert_eq!(a.max_drift, b.max);
                    assert_eq!(a.avg_drift, b.mean);
                    assert_eq!(a.torsion_ratio, b.max_over_avg);
                }
                (None, None) => {}
                other => panic!("{other:?}"),
            }
        }
    }
}

/// The storey stiffness basis is an undoable choice that keeps the results;
/// the flexible verification building gets centres of rigidity with its
/// floors made rigid and drifts at the centres of mass.
#[test]
fn storey_stiffness_basis_and_flexible_storeys() {
    let mut s = building();
    s.generate_storeys(&StoreySource::GridZ, None).unwrap();
    s.analyze().unwrap();
    let res = s.storey_results().unwrap();
    assert!(res.storeys.iter().all(|st| st.rigidity_basis == Some(keystone_solver::RigidityBasis::FloorMadeRigid) && st.centre_of_rigidity.is_some()));
    assert!(res.notes.iter().any(|n| n.contains("floor made rigid")));
    let src = ResultSource::Case(s.model.cases.find("DEAD").unwrap());
    let lat = s.model.cases.ids().find(|&c| res.rows_of(ResultSource::Case(c), "").first().is_some_and(|r| r.shear.unwrap()[0].abs() > 1.0));
    let src = lat.map(ResultSource::Case).unwrap_or(src);
    let before = res.rows_of(src, "").iter().map(|r| (r.stiffness, r.drift[0].map(|d| d.mean), r.cm_drift)).collect::<Vec<_>>();
    let changed = s.set_storey_stiffness(StoreyStiffnessBasis::CentreOfMassDrift).unwrap().unwrap();
    assert!(!changed.results_cleared, "a results option");
    let after = s.storey_results().unwrap();
    for (row, (_, mean, cm)) in after.rows_of(src, "").iter().zip(&before) {
        let (Some(v), Some(cm)) = (row.shear, cm) else { continue };
        if cm[0].abs() > 0.0 {
            close(row.stiffness[0].unwrap(), v[0].abs() / cm[0].abs(), 1e-9 * v[0].abs() / cm[0].abs(), "V / drift at the centre of mass");
        }
        assert!(mean.is_some());
    }
    assert!(s.set_storey_stiffness(StoreyStiffnessBasis::CentreOfMassDrift).unwrap().is_none(), "no change, no undo step");
    assert!(!s.undo().unwrap().results_cleared);
    assert_eq!(s.model.storey_stiffness, StoreyStiffnessBasis::MeanDrift);
}

/// Two floors carried by joint masses only: the centre of mass is Σm·x/Σm;
/// a rigid diaphragm on four cantilever columns gives the centre of rigidity.
#[test]
fn centre_of_mass_and_rigidity_by_hand() {
    let mut m = Model::new("cm");
    let mat = m.materials.insert(Material::steel("S", 355e6, 490e6));
    m.options.mass_source = MassSource { element_self_mass: false, joint_mass: true, patterns: Vec::new(), ..Default::default() };
    let d = m.diaphragms.insert(Diaphragm { name: "D1".into() });
    let corners = [[0.0, 0.0], [8.0, 0.0], [8.0, 5.0], [0.0, 5.0]];
    let masses = [1000.0, 2000.0, 1500.0, 500.0];
    let factors = [1.0, 2.0, 1.0, 1.0];
    let h = 3.0;
    for k in 0..4 {
        let p = SectionProperties { area: 0.02, torsion: 1e-6, i33: 1e-4 * factors[k], i22: 1e-4 * factors[k], ..Default::default() };
        let sec = m.sections.insert(FrameSection::new(format!("C{k}"), mat, SectionShape::General(p)));
        let b = m.add_joint([corners[k][0], corners[k][1], 0.0]);
        let t = m.add_joint([corners[k][0], corners[k][1], h]);
        m.joints[b].restraint = restraint::FIXED;
        m.joints[t].diaphragm = Some(d);
        m.joints[t].mass = [masses[k], masses[k], masses[k], 0.0, 0.0, 0.0];
        m.add_frame(b, t, sec);
    }
    m.add_pattern_with_case("DEAD", PatternType::Dead, 0.0);
    let mut s = Session::new(m);
    s.generate_storeys(&StoreySource::Diaphragms, None).unwrap();
    s.analyze().unwrap();
    let res = s.storey_results().unwrap();
    let st = &res.storeys[0];
    assert_eq!(st.diaphragm, Some(d));
    let total: f64 = masses.iter().sum();
    let xm = (0..4).map(|k| masses[k] * corners[k][0]).sum::<f64>() / total;
    let ym = (0..4).map(|k| masses[k] * corners[k][1]).sum::<f64>() / total;
    close(st.mass[0], total, 1e-9, "storey mass");
    let cm = st.centre_of_mass.unwrap();
    eprintln!("centre of mass ({:.6}, {:.6}), hand ({xm:.6}, {ym:.6})", cm[0], cm[1]);
    close(cm[0], xm, 1e-12, "x of the centre of mass");
    close(cm[1], ym, 1e-12, "y of the centre of mass");
    // Equal kx = ky per column, proportional to the factors.
    let x = (0..4).map(|k| factors[k] * corners[k][0]).sum::<f64>() / factors.iter().sum::<f64>();
    let y = (0..4).map(|k| factors[k] * corners[k][1]).sum::<f64>() / factors.iter().sum::<f64>();
    let cr = st.centre_of_rigidity.unwrap();
    eprintln!("centre of rigidity ({:.6}, {:.6}), hand ({x:.6}, {y:.6})", cr[0], cr[1]);
    close(cr[0], x, 1e-9, "x of the centre of rigidity");
    close(cr[1], y, 1e-9, "y of the centre of rigidity");
}

// ---- floors ------------------------------------------------------------------------------

fn floor_rows(s: &Session) -> Vec<Storey> {
    s.model.storeys_bottom_up().into_iter().map(|(_, s)| s.clone()).collect()
}

#[test]
fn floor_table_edits_move_the_model_in_one_undo_step() {
    let mut s = building();
    s.generate_storeys(&StoreySource::GridZ, None).unwrap();
    s.analyze().unwrap();
    let original = s.model.clone();
    let levels = s.model.floor_levels();
    // Renaming keeps the results.
    let mut rows = floor_rows(&s);
    rows[0].name = "Ground".into();
    let c = s.apply_floor_table(rows.clone(), levels[0], keystone_core::edit::InnerJoints::Proportional, true).unwrap().unwrap();
    assert!(!c.results_cleared);
    assert_eq!(floor_rows(&s)[0].name, "Ground");
    // A taller first storey moves every joint above it up by the difference.
    let dh = 0.5;
    for r in rows.iter_mut() {
        r.elevation += dh;
    }
    let top_before = s.model.joints.values().map(|j| j.position[2]).fold(f64::MIN, f64::max);
    let c = s.apply_floor_table(rows, levels[0], keystone_core::edit::InnerJoints::Proportional, true).unwrap().unwrap();
    assert!(c.results_cleared);
    let top_after = s.model.joints.values().map(|j| j.position[2]).fold(f64::MIN, f64::max);
    close(top_after, top_before + dh, 1e-9, "top of the building");
    close(floor_rows(&s)[0].height, levels[1] - levels[0] + dh, 1e-12, "first storey height");
    assert!(s.model.grid.z.iter().any(|&z| (z - (levels[1] + dh)).abs() < 1e-9), "Z grid line follows the level");
    s.analyze().unwrap();
    // Two undos return to the original model.
    s.undo();
    s.undo();
    assert_eq!(s.model, original);
    // Bad tables are refused.
    let mut bad = floor_rows(&s);
    bad[1].elevation = bad[0].elevation;
    assert!(s.apply_floor_table(bad, levels[0], Default::default(), true).is_err());
    let mut bad = floor_rows(&s);
    bad[1].similar_to = Some("missing".into());
    assert!(s.apply_floor_table(bad, levels[0], Default::default(), true).is_err());
}

#[test]
fn insert_delete_and_copy_floors() {
    let mut s = building();
    s.generate_storeys(&StoreySource::GridZ, None).unwrap();
    let original = s.model.clone();
    let n = s.model.storeys.len();
    let frames = s.model.frames.len();
    s.insert_floors(2, &[3.0], &["Transfer".into()], keystone_core::edit::InsertMode::KeepHeights, Some(1)).unwrap();
    assert_eq!(s.model.storeys.len(), n + 1);
    assert!(s.model.frames.len() > frames);
    assert!(s.model.validate().iter().all(|i| i.severity != keystone_core::Severity::Error));
    s.delete_floor(2, false).unwrap();
    assert_eq!(s.model.storeys.len(), n);
    assert_eq!(s.model.frames.len(), frames, "deleting the inserted copy gives back the frames");
    assert_eq!(s.model.floor_levels(), original.floor_levels());
    s.undo();
    s.undo();
    assert_eq!(s.model, original);
    assert!(s.delete_floor(99, false).is_err());
    // Copying a storey onto one that has all its objects already is refused.
    assert!(s.copy_floor(1, &[2]).is_err());
    assert!(s.copy_floor(1, &[1]).is_err(), "no other storey chosen");
}

#[test]
fn drawing_on_similar_floors_is_one_undo_step() {
    use keystone_core::edit::FloorScope;
    let mut s = building();
    s.generate_storeys(&StoreySource::GridZ, None).unwrap();
    let mut rows = floor_rows(&s);
    let master = rows[1].name.clone();
    for r in rows.iter_mut().skip(2) {
        r.similar_to = Some(master.clone());
    }
    let base = s.model.floor_levels()[0];
    s.apply_floor_table(rows, base, Default::default(), true).unwrap();
    let before = s.model.clone();
    let z = s.model.floor_levels()[2];
    let section = s.model.sections.first_id().unwrap();
    let mark = s.object_mark();
    s.edit("Drew frame", |m| {
        m.add_frame_between([0.37, 0.41, z], [1.37, 0.41, z], section);
    });
    let c = s.copy_drawn_to_floors(&mark, FloorScope::Similar).unwrap();
    assert!(c.description.starts_with("Drew frame"), "{}", c.description);
    let similar = s.model.storeys.len() - 2;
    assert_eq!(s.model.frames.len(), before.frames.len() + 1 + similar, "on the master and every similar storey");
    s.undo();
    assert_eq!(s.model, before, "one undo removes the frame and its copies");
    let mark = s.object_mark();
    assert!(s.copy_drawn_to_floors(&mark, FloorScope::All).is_none(), "nothing new drawn");
}
