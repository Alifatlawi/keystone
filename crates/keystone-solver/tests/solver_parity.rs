//! The equation solvers (roadmap P2): automatic choice, the option that forces
//! one, and the diagnostics both must report alike. Every `analyze` here runs
//! both solvers and checks they agree (see `parity`), so a mechanism or
//! ill-conditioning must be reported at the same joint and DOF by both.

use keystone_core::*;
use keystone_solver::*;

mod parity;
use parity::analyze;

fn steel_section(m: &mut Model, i_factor: f64) -> SectionId {
    let mat = m.materials.insert(Material::steel("S355", 355e6, 490e6));
    let mut props = SectionShape::Rectangle { depth: 0.4, width: 0.2 }.properties();
    props.i33 *= i_factor;
    props.i22 *= i_factor;
    props.area *= i_factor;
    props.torsion *= i_factor;
    m.sections.insert(FrameSection::new(format!("S{i_factor}"), mat, SectionShape::General(props)))
}

/// Portal frame in the XZ plane with a lateral load at the top left.
fn portal(base: [bool; 6], beam_releases: Releases) -> (Model, CaseId) {
    let mut m = Model::new("portal");
    m.options.active_dofs = AnalysisOptions::PLANE_FRAME_XZ;
    let sec = steel_section(&mut m, 1.0);
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([0.0, 0.0, 4.0]);
    let c = m.add_joint([6.0, 0.0, 4.0]);
    let d = m.add_joint([6.0, 0.0, 0.0]);
    m.joints[a].restraint = base;
    m.joints[d].restraint = base;
    m.add_frame(a, b, sec);
    let beam = m.add_frame(b, c, sec);
    m.frames[beam].releases = beam_releases;
    m.add_frame(d, c, sec);
    let (pattern, case) = m.add_pattern_with_case("H", PatternType::Wind, 0.0);
    m.add_joint_load(pattern, b, [10e3, 0.0, 0.0, 0.0, 0.0, 0.0]);
    (m, case)
}

#[test]
fn a_mechanism_is_reported_at_the_same_joint() {
    // Pinned bases and a beam pinned at both ends: the frame sways freely.
    let (m, _) = portal(restraint::PINNED, Releases::PINNED);
    match analyze(&m) {
        Err(AnalysisError::Unstable { .. }) => {}
        other => panic!("expected a mechanism, got {other:?}"),
    }
    // Fixed bases make the same frame stable.
    let (m, case) = portal(restraint::FIXED, Releases::PINNED);
    let r = analyze(&m).unwrap();
    assert!(r.cases.contains_key(&case));
}

#[test]
fn ill_conditioning_is_reported_at_the_same_joints() {
    // A cantilever whose upper half is 1e8 times stiffer than its lower half:
    // eliminating across the stiff part loses about eight digits.
    let mut m = Model::new("stiff link");
    let soft = steel_section(&mut m, 1.0);
    let stiff = steel_section(&mut m, 1.0e8);
    let a = m.add_joint([0.0, 0.0, 0.0]);
    let b = m.add_joint([0.0, 0.0, 3.0]);
    let c = m.add_joint([0.0, 0.0, 6.0]);
    m.joints[a].restraint = restraint::FIXED;
    m.add_frame(a, b, soft);
    m.add_frame(b, c, stiff);
    let (pattern, _) = m.add_pattern_with_case("H", PatternType::Wind, 0.0);
    m.add_joint_load(pattern, c, [1e3, 2e3, 0.0, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    assert!(
        r.warnings.iter().any(|w| w.text.starts_with("Ill-conditioning at joint")),
        "expected ill-conditioning warnings, got {:?}",
        r.warnings
    );
}

/// A frame of about 1,500 equations (above the automatic threshold).
fn larger_frame() -> Model {
    let mut m = Model::new("larger frame");
    let sec = steel_section(&mut m, 1.0);
    let (nx, ny, storeys) = (4, 4, 10);
    let mut joint = std::collections::HashMap::new();
    for k in 0..=storeys {
        for j in 0..=ny {
            for i in 0..=nx {
                let id = m.add_joint([6.0 * i as f64, 5.0 * j as f64, 3.5 * k as f64]);
                if k == 0 {
                    m.joints[id].restraint = restraint::FIXED;
                }
                joint.insert((i, j, k), id);
            }
        }
    }
    for k in 1..=storeys {
        for j in 0..=ny {
            for i in 0..=nx {
                m.add_frame(joint[&(i, j, k - 1)], joint[&(i, j, k)], sec);
                if i > 0 {
                    m.add_frame(joint[&(i - 1, j, k)], joint[&(i, j, k)], sec);
                }
                if j > 0 {
                    m.add_frame(joint[&(i, j - 1, k)], joint[&(i, j, k)], sec);
                }
            }
        }
    }
    let (pattern, _) = m.add_pattern_with_case("H", PatternType::Wind, 0.0);
    m.add_joint_load(pattern, joint[&(nx, ny, storeys)], [10e3, 5e3, 0.0, 0.0, 0.0, 0.0]);
    m.cases.insert(LoadCase { name: "MODAL".into(), kind: LoadCaseKind::Modal { modes: 6, use_pdelta: false } });
    m
}

#[test]
fn automatic_choice_and_the_option() {
    let (small, _) = portal(restraint::FIXED, Releases::NONE);
    assert_eq!(keystone_solver::analyze(&small).unwrap().stats.solver, "skyline");
    let mut forced = small.clone();
    forced.options.equation_solver = EquationSolver::Sparse;
    assert_eq!(keystone_solver::analyze(&forced).unwrap().stats.solver, "sparse");

    let big = larger_frame();
    let r = analyze(&big).unwrap();
    assert!(r.stats.equations >= linalg::factorization::AUTO_SPARSE_FROM);
    assert_eq!(r.stats.solver, "skyline", "the parity helper returns the skyline result for Auto");
    let auto = keystone_solver::analyze(&big).unwrap();
    assert_eq!(auto.stats.solver, "sparse");
    // The sparse factor stores less than the skyline profile.
    assert!(auto.stats.factor_entries < auto.stats.profile, "{:?}", auto.stats);
    let mut forced = big.clone();
    forced.options.equation_solver = EquationSolver::Skyline;
    let sky = keystone_solver::analyze(&forced).unwrap();
    assert_eq!(sky.stats.solver, "skyline");
    assert_eq!(sky.stats.factor_entries, sky.stats.profile);
}
