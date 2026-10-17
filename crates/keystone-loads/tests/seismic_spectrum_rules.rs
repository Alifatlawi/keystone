//! Response spectrum cases with code rules, and the user-defined seismic
//! loads, checked against hand calculations.
//!
//! * ASCE 7-22 12.9.1.4.1: where Vt < V the forces are multiplied by V/Vt
//!   (V of the equivalent lateral force procedure, 12.8); 12.9.1.4.2: drifts
//!   by Cs·W/Vt only where Cs is set by Eq. 12.8-7.
//! * ASCE 7-22 12.9.1.5 / 12.8.4.2 and EN 1998-1 4.3.3.3.3: accidental torsion
//!   as static storey moments Mt = e·Fi, e = 0.05·L, added to the spectrum
//!   results with either sign.
//! * User coefficient: V = C·W, Fx = V·wx·hx^k / Σ wi·hi^k; user storey forces
//!   applied as given.
//!
//! The models are columns with lumped joint masses (only joint masses in the
//! mass source), so every storey weight and modal mass is exact; a constant
//! spectrum Sa makes the spectrum base shear of a one-mode direction
//! Vt = m·Sa·g.

use keystone_core::seismic::*;
use keystone_core::*;
use keystone_loads::seismic::{self, Direction};
use keystone_solver::{AnalysisResults, CaseResult};


/// Columns at the corners of an `lx` × `ly` plan (one column when both are
/// zero), fixed at z = 0, joints at `levels` (height m, mass kg) sharing each
/// level's mass equally; with `diaphragm` every level is a rigid diaphragm
/// and the columns have no torsional stiffness (the torque is carried by the
/// columns' bending only, so it splits as Mt·y/Σ(x² + y²) by hand).
fn stick(levels: &[(f64, f64)], lx: f64, ly: f64, diaphragm: bool) -> Model {
    let mut m = Model::new("stick");
    let steel = m.materials.insert(Material::steel("STEEL", 345.0e6, 450.0e6));
    let col = m.sections.insert(FrameSection::new("COL", steel, SectionShape::Pipe { diameter: 0.5, thickness: 0.02 }));
    let corners: Vec<[f64; 2]> = if lx == 0.0 && ly == 0.0 { vec![[0.0, 0.0]] } else { vec![[0.0, 0.0], [lx, 0.0], [lx, ly], [0.0, ly]] };
    let floors: Vec<Option<DiaphragmId>> =
        levels.iter().enumerate().map(|(k, _)| diaphragm.then(|| m.diaphragms.insert(Diaphragm { name: format!("D{}", k + 1) }))).collect();
    for c in &corners {
        let mut below = m.add_joint([c[0], c[1], 0.0]);
        m.joints[below].restraint = restraint::FIXED;
        for (k, &(h, mass)) in levels.iter().enumerate() {
            let j = m.add_joint([c[0], c[1], h]);
            let share = mass / corners.len() as f64;
            m.joints[j].mass = [share, share, share, 0.0, 0.0, 0.0];
            m.joints[j].diaphragm = floors[k];
            let f = m.add_frame(below, j, col);
            if diaphragm {
                m.frames[f].modifiers = Some(PropertyModifiers { torsion: 0.0, ..PropertyModifiers::ONE });
            }
            below = j;
        }
    }
    m.options.mass_source = MassSource { element_self_mass: false, joint_mass: true, patterns: Vec::new(), ..Default::default() };
    m
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1e-12)
}

/// A modal case and a response spectrum case in X (and Y) with a constant
/// spectrum Sa (g).
fn spectrum_case(m: &mut Model, sa: f64, directions: &[usize], rules: SpectrumRules) -> CaseId {
    let modal = match m.cases.find("MODAL") {
        Some(c) => c,
        None => m.cases.insert(LoadCase::modal("MODAL", 6)),
    };
    let f = m.spectra.insert(SpectrumFunction { name: format!("SA{}", m.spectra.len()), kind: SpectrumKind::UserDefined { points: vec![[0.0, sa]] } });
    let loads = directions.iter().map(|&direction| SpectrumLoad { direction, function: f, scale: 1.0 }).collect();
    let name = m.cases.unique_name("RS");
    m.cases.insert(LoadCase::new(name, LoadCaseKind::ResponseSpectrum {
        modal_case: modal,
        loads,
        modal_combination: ModalCombination::Cqc,
        directional_combination: DirectionalCombination::Srss,
        damping: 0.05,
        rules,
    }))
}

fn spectrum(r: &AnalysisResults, c: CaseId) -> &keystone_solver::SpectrumResult {
    match &r.cases[&c] {
        CaseResult::Spectrum(s) => s,
        other => panic!("not a spectrum result: {other:?}"),
    }
}

fn user_coefficient(c: f64, k: f64) -> SeismicLoads {
    let mut def = SeismicLoads::new(SeismicCode::UserCoefficient(UserCoefficient { c: [c, c], k: [k, k] }));
    def.torsion = TorsionMode::None;
    def
}

fn scaled(displacements: DisplacementScaling) -> SpectrumRules {
    SpectrumRules { scaling: Some(BaseShearScaling { displacements, ..Default::default() }), torsion: false }
}

/// One column, H = 3.5 m, m = 10 t at the top. Sa = 0.2 g: one mode in X
/// with all the mass, Vt = m·Sa·g = 10 000 × 0.2 × 9.80665 = 19 613.3 N.
/// User coefficient C = 0.3: V = 0.3·W = 29 419.95 N. Factor V/Vt = 1.5;
/// scaled base shear 29 419.95 N and base moment V·H = 102 969.8 N·m.
/// Displacements: not scaled (Cs is no code minimum), × 1.5 "as forces".
#[test]
fn spectrum_scaled_to_the_static_base_shear() {
    let mut m = stick(&[(3.5, 10_000.0)], 0.0, 0.0, false);
    let (out, _) = seismic::generate(&mut m, &user_coefficient(0.3, 1.0), None).unwrap();
    let v = out.direction(Direction::X).unwrap().base_shear;
    assert!(close(v, 29_419.95, 1e-6), "V = {v}");
    let g = m.seismic.as_ref().unwrap().generated_direction(0).unwrap();
    assert!(close(g.base_shear, 29_419.95, 1e-6) && !g.minimum);

    let plain = spectrum_case(&mut m, 0.2, &[0], SpectrumRules::default());
    let code = spectrum_case(&mut m, 0.2, &[0], scaled(DisplacementScaling::CodeMinimum));
    let as_forces = spectrum_case(&mut m, 0.2, &[0], scaled(DisplacementScaling::AsForces));
    let r = keystone_solver::analyze(&m).unwrap();
    let top = m.joints.ids().find(|&j| m.joints[j].position[2] > 1.0).unwrap();
    let base = m.joints.ids().find(|&j| m.joints[j].position[2] == 0.0).unwrap();

    let p = spectrum(&r, plain);
    assert!(p.rules.is_none(), "no rules: nothing recorded (results unchanged)");
    assert!(close(p.max.base_reaction[0].abs(), 19_613.3, 1e-6), "Vt = {}", p.max.base_reaction[0]);

    let s = spectrum(&r, code);
    let d = s.rules.as_ref().unwrap().direction(0).unwrap();
    assert!(close(d.spectrum_base_shear, 19_613.3, 1e-6));
    assert_eq!(d.static_base_shear.map(|v| (v * 100.0).round() / 100.0), Some(29_419.95));
    assert!(close(d.force_factor, 1.5, 1e-9), "factor {}", d.force_factor);
    assert_eq!(d.displacement_factor, 1.0);
    assert!(close(s.max.base_reaction[0].abs(), 29_419.95, 1e-6));
    assert!(close(s.max.reactions[&base][4].abs(), 102_969.8, 1e-6), "M = {}", s.max.reactions[&base][4]);
    assert!(close(s.max.displacements[&top][0], p.max.displacements[&top][0], 1e-12));
    assert!(s.rules.as_ref().unwrap().trace.iter().any(|l| l.contains("12.9.1.4.1") && l.contains("1.5000")));

    let a = spectrum(&r, as_forces);
    assert!(close(a.max.displacements[&top][0], 1.5 * p.max.displacements[&top][0], 1e-9));
    assert!(close(a.max.base_reaction[0].abs(), 29_419.95, 1e-6));
    // The message list names the factor.
    assert!(r.warnings.iter().any(|w| w.text.contains("forces × 1.500")), "{:?}", r.warnings);
    // A horizontal section cut through the column gets the same factor:
    // its shear is V, not Vt.
    let cut = SectionCut::horizontal("MID", 1.75);
    let geo = keystone_solver::post::section_cuts::prepare(&m, &r.mesh, &cut).unwrap();
    let f = keystone_solver::post::cut_forces(&m, &r, &geo, ResultSource::Case(code)).unwrap();
    assert!(close(f.max[0].abs(), 29_419.95, 1e-6), "cut Vx {}", f.max[0]);
    let f = keystone_solver::post::cut_forces(&m, &r, &geo, ResultSource::Case(plain)).unwrap();
    assert!(close(f.max[0].abs(), 19_613.3, 1e-6), "cut Vx {}", f.max[0]);
}

/// Vt ≥ V: no reduction (ASCE 7-22 asks for scaling up only). C = 0.1:
/// V = 9 806.65 N < Vt = 19 613.3 N, factor 1, results as without rules.
#[test]
fn spectrum_above_the_static_base_shear_is_not_reduced() {
    let mut m = stick(&[(3.5, 10_000.0)], 0.0, 0.0, false);
    seismic::generate(&mut m, &user_coefficient(0.1, 1.0), None).unwrap();
    let plain = spectrum_case(&mut m, 0.2, &[0], SpectrumRules::default());
    let code = spectrum_case(&mut m, 0.2, &[0], scaled(DisplacementScaling::AsForces));
    let r = keystone_solver::analyze(&m).unwrap();
    let (p, s) = (spectrum(&r, plain), spectrum(&r, code));
    assert_eq!(s.rules.as_ref().unwrap().directions[0].force_factor, 1.0);
    assert_eq!(p.max, s.max, "factor 1 leaves every value bit-identical");
    // A share of 80 % (another code's rule) and a given V of 30 kN: 0.8·30 000/19 613.3.
    let given = SpectrumRules { scaling: Some(BaseShearScaling { base_shear: [Some(30_000.0), None], ratio: 0.8, displacements: DisplacementScaling::CodeMinimum }), torsion: false };
    let c = spectrum_case(&mut m, 0.2, &[0], given);
    let r = keystone_solver::analyze(&m).unwrap();
    let d = &spectrum(&r, c).rules.as_ref().unwrap().directions[0];
    assert!(close(d.force_factor, 0.8 * 30_000.0 / 19_613.3, 1e-6), "{}", d.force_factor);
}

/// Scaling without a static base shear is refused with what to do.
#[test]
fn scaling_needs_a_base_shear() {
    let mut m = stick(&[(3.5, 10_000.0)], 0.0, 0.0, false);
    spectrum_case(&mut m, 0.2, &[0], scaled(DisplacementScaling::CodeMinimum));
    let e = keystone_solver::analyze(&m).unwrap_err().to_string();
    assert!(e.contains("Seismic loads") && e.contains("given base shear"), "{e}");
}

/// ASCE 7-22 with S1 ≥ 0.6 g so that Cs = 0.5·S1/(R/Ie) (12.8-7) governs:
/// SDS = 0.3, SD1 = 0.1, S1 = 0.8, R = 8, Ie = 1, hn = 3.5 m ("all other"
/// systems: Ta = 0.02·11.48^0.75 = 0.125 s). 12.8-3: 0.0375; 12.8-4: 0.10;
/// 12.8-6: 0.0132; 12.8-7: 0.05 → Cs = 0.05, V = 0.05·W = 4 903.3 N.
/// Sa = 0.04 g: Vt = 3 922.7 N < Cs·W, so 12.9.1.4.2 scales the drifts by
/// Cs·W/Vt = 1.25, as the forces.
#[test]
fn drifts_scaled_where_the_minimum_cs_governs() {
    let mut m = stick(&[(3.5, 10_000.0)], 0.0, 0.0, false);
    let p = Asce7Elf { sds: 0.3, sd1: 0.1, s1: 0.8, r: 8.0, ..Default::default() };
    let mut def = SeismicLoads::new(SeismicCode::Asce7_22(p));
    def.torsion = TorsionMode::None;
    let (out, _) = seismic::generate(&mut m, &def, None).unwrap();
    let x = out.direction(Direction::X).unwrap();
    assert_eq!((x.governing, x.minimum), ("12.8-7", true));
    assert!(close(x.coefficient, 0.05, 1e-12));
    let g = m.seismic.as_ref().unwrap().generated_direction(0).unwrap().clone();
    assert!(g.minimum && g.governing == "12.8-7");
    let plain = spectrum_case(&mut m, 0.04, &[0], SpectrumRules::default());
    let code = spectrum_case(&mut m, 0.04, &[0], scaled(DisplacementScaling::CodeMinimum));
    let r = keystone_solver::analyze(&m).unwrap();
    let top = m.joints.ids().find(|&j| m.joints[j].position[2] > 1.0).unwrap();
    let d = &spectrum(&r, code).rules.as_ref().unwrap().directions[0];
    assert!(close(d.force_factor, 1.25, 1e-9) && close(d.displacement_factor, 1.25, 1e-9), "{d:?}");
    assert!(close(spectrum(&r, code).max.displacements[&top][0], 1.25 * spectrum(&r, plain).max.displacements[&top][0], 1e-9));

    // With the 12.8-3 branch governing (S1 < 0.6 g) the drifts stay unscaled.
    let mut m = stick(&[(3.5, 10_000.0)], 0.0, 0.0, false);
    let p = Asce7Elf { sds: 0.3, sd1: 0.1, s1: 0.4, r: 8.0, ..Default::default() };
    let mut def = SeismicLoads::new(SeismicCode::Asce7_22(p));
    def.torsion = TorsionMode::None;
    seismic::generate(&mut m, &def, None).unwrap();
    assert!(!m.seismic.as_ref().unwrap().generated[0].minimum);
    let code = spectrum_case(&mut m, 0.02, &[0], scaled(DisplacementScaling::CodeMinimum));
    let r = keystone_solver::analyze(&m).unwrap();
    let d = &spectrum(&r, code).rules.as_ref().unwrap().directions[0];
    // V = 0.0375·W, Vt = 0.02·W: forces × 1.875, drifts × 1.
    assert!(close(d.force_factor, 1.875, 1e-9) && d.displacement_factor == 1.0, "{d:?}");
}

/// Symmetric one-storey building, four corner columns of a 6 × 5 m plan,
/// rigid diaphragm, m = 40 t. User coefficient C = 0.15: V = F1 = 0.15·W =
/// 58 839.9 N. Accidental torsion for X: e = 0.05·Ly = 0.25 m, Mt = e·F1 =
/// 14 709.98 N·m (the torsion pattern). Spectrum Sa = 0.1 g scaled to V
/// (factor 1.5). Each column's X shear: V/4 from the translation plus the
/// torque share Mt·b/Σ(x² + y²) = Mt·2.5/(4·(3² + 2.5²)) (equal columns,
/// no torsional stiffness): 14 709.98 + 602.87 = 15 312.85 N, an increase of
/// e·b/(a² + b²) = 0.25·2.5/15.25 = 4.098 %.
#[test]
fn accidental_torsion_added_to_the_spectrum() {
    let mut m = stick(&[(3.5, 40_000.0)], 6.0, 5.0, true);
    let mut def = user_coefficient(0.15, 1.0);
    def.torsion = TorsionMode::InPatterns;
    def.spectrum_torsion = true;
    let (out, applied) = seismic::generate(&mut m, &def, None).unwrap();
    let names: Vec<&str> = applied.patterns.iter().map(|&p| m.patterns[p].name.as_str()).collect();
    assert_eq!(names, ["EQX+e", "EQX-e", "EQX-T", "EQY+e", "EQY-e", "EQY-T"]);
    let x = out.direction(Direction::X).unwrap();
    assert!(close(x.base_shear, 58_839.9, 1e-6));
    assert!(close(x.forces[0].torsion, 14_709.98, 1e-6), "Mt = {}", x.forces[0].torsion);
    // The torsion pattern holds Mt alone: Σ Mz of its joint loads, no force.
    let gx = m.seismic.as_ref().unwrap().generated_direction(0).unwrap().torsion.unwrap();
    assert_eq!(m.patterns[gx].name, "EQX-T");
    let loads: Vec<&JointLoad> = m.joint_loads.iter().filter(|l| l.pattern == gx).collect();
    let mz: f64 = loads.iter().map(|l| l.values[5]).sum();
    assert!(close(mz.abs(), 14_709.98, 1e-6) && loads.iter().all(|l| l.values[0] == 0.0 && l.values[1] == 0.0));

    let rules = SpectrumRules { scaling: Some(BaseShearScaling::default()), torsion: true };
    let c = spectrum_case(&mut m, 0.1, &[0], rules);
    let plain = spectrum_case(&mut m, 0.1, &[0], SpectrumRules::default());
    let r = keystone_solver::analyze(&m).unwrap();
    let s = spectrum(&r, c);
    let d = &s.rules.as_ref().unwrap().directions[0];
    assert!(close(d.force_factor, 1.5, 1e-6), "{d:?}");
    assert_eq!(d.torsion.as_deref(), Some("EQX-T"));
    let bases: Vec<JointId> = m.joints.ids().filter(|&j| m.joints[j].position[2] == 0.0).collect();
    assert_eq!(bases.len(), 4);
    for &b in &bases {
        let shear = s.max.reactions[&b][0];
        assert!(close(shear, 15_312.85, 1e-5), "column shear {shear}");
        let plain_shear = spectrum(&r, plain).max.reactions[&b][0];
        assert!(close(shear / (1.5 * plain_shear), 1.0 + 0.25 * 2.5 / 15.25, 1e-5), "increase {}", shear / (1.5 * plain_shear));
    }
}

/// The torsion rule without the torsion pattern is refused with the fix.
#[test]
fn torsion_needs_the_pattern() {
    let mut m = stick(&[(3.5, 40_000.0)], 6.0, 5.0, true);
    let mut def = user_coefficient(0.15, 1.0);
    def.torsion = TorsionMode::InPatterns;
    seismic::generate(&mut m, &def, None).unwrap();
    spectrum_case(&mut m, 0.1, &[0], SpectrumRules { scaling: None, torsion: true });
    let e = keystone_solver::analyze(&m).unwrap_err().to_string();
    assert!(e.contains("torsion pattern"), "{e}");
    // With separate torsion patterns they exist without the option.
    def.torsion = TorsionMode::SeparatePatterns;
    seismic::generate(&mut m, &def, None).unwrap();
    assert!(m.seismic.as_ref().unwrap().generated.iter().all(|g| g.torsion.is_some()));
    keystone_solver::analyze(&m).unwrap();
}

/// User coefficient on three storeys (h = 3, 6, 9 m; 100, 100, 80 t; plan
/// 6 × 5 m): W = 280 t·g = 2 745 862 N, C = 0.12 → V = 329 503.4 N; k = 1:
/// Σ w·h ∝ 300 + 600 + 720 = 1 620 → F = 61 019.2, 122 038.3, 146 446.0 N;
/// Mt (X, e = 0.25 m) = 15 254.8, 30 509.6, 36 611.5 N·m. k = 2:
/// Σ w·h² ∝ 900 + 3 600 + 6 480 = 10 980 → F3 = V·6 480/10 980 = 194 459.1 N.
#[test]
fn user_coefficient_by_hand() {
    let mut m = stick(&[(3.0, 100_000.0), (6.0, 100_000.0), (9.0, 80_000.0)], 6.0, 5.0, false);
    let mut def = user_coefficient(0.12, 1.0);
    def.torsion = TorsionMode::InPatterns;
    let out = seismic::compute(&m, &def, None).unwrap();
    let x = out.direction(Direction::X).unwrap();
    assert!(close(x.weight, 2_745_862.0, 1e-9));
    assert!(close(x.base_shear, 329_503.44, 1e-8));
    for (f, (fh, mt)) in x.forces.iter().zip([(61_019.16, 15_254.79), (122_038.31, 30_509.58), (146_445.97, 36_611.49)]) {
        assert!(close(f.force, fh, 1e-7), "F {} vs {fh}", f.force);
        assert!(close(f.torsion, mt, 1e-6), "Mt {} vs {mt}", f.torsion);
    }
    // In Y: e = 0.05·6 = 0.3 m.
    let y = out.direction(Direction::Y).unwrap();
    assert!(close(y.forces[2].torsion, 146_445.97 * 0.3, 1e-7));
    def.code = SeismicCode::UserCoefficient(UserCoefficient { c: [0.12, 0.12], k: [2.0, 2.0] });
    let out = seismic::compute(&m, &def, None).unwrap();
    assert!(close(out.direction(Direction::X).unwrap().forces[2].force, 329_503.44 * 6_480.0 / 10_980.0, 1e-9));

    // Generated and analysed: the base reaction of EQX+e is −V.
    def.code = SeismicCode::UserCoefficient(UserCoefficient { c: [0.12, 0.12], k: [1.0, 1.0] });
    let (_, applied) = seismic::generate(&mut m, &def, None).unwrap();
    let r = keystone_solver::analyze(&m).unwrap();
    let CaseResult::Static(s) = &r.cases[&applied.cases[0]] else { panic!() };
    assert!(close(-s.base_reaction[0], 329_503.44, 1e-8));
    assert!(seismic::combination_hint(&m).is_none(), "no ASCE parameters for the combination wizard");
}

/// User storey forces on two storeys of the 6 × 5 m plan (centre of mass at
/// x = 3, y = 2.5): L1 Fx = 100 kN at the centre of mass, Fy = 50 kN with a
/// moment 20 kN·m; L2 Fx = 150 kN at y = 3.0 (moment −(3.0 − 2.5)·150 =
/// −75 kN·m about the centre of mass), Fy = 80 kN at x = 4.0
/// (+(4 − 3)·80 = 80 kN·m). Without accidental torsion: X base shear 250 kN,
/// reaction Mz = Σ y·Fx = 2.5·100 + 3.0·150 = 700 kN·m; Y base shear
/// 130 kN, reaction Mz = −(Σ x·Fy + ΣM) = −(3·50 + 4·80 + 20) = −490 kN·m.
#[test]
fn user_storey_forces_by_hand() {
    let mut m = stick(&[(3.0, 100_000.0), (6.0, 100_000.0)], 6.0, 5.0, false);
    let rows = vec![
        UserStoreyForce { storey: "L1".into(), force: [100e3, 50e3], moment: [0.0, 20e3], point: None },
        UserStoreyForce { storey: "L2".into(), force: [150e3, 80e3], moment: [0.0, 0.0], point: Some([4.0, 3.0]) },
    ];
    let mut def = SeismicLoads::new(SeismicCode::UserForces(UserStoreyForces { rows: rows.clone() }));
    def.torsion = TorsionMode::None;
    let (out, applied) = seismic::generate(&mut m, &def, None).unwrap();
    let x = out.direction(Direction::X).unwrap();
    assert!(close(x.base_shear, 250e3, 1e-12));
    assert!(close(x.forces[1].moment, -75e3, 1e-12) && close(x.forces[0].shear, 250e3, 1e-12) && close(x.forces[1].shear, 150e3, 1e-12));
    assert!(close(x.overturning, 100e3 * 3.0 + 150e3 * 6.0, 1e-12));
    let r = keystone_solver::analyze(&m).unwrap();
    let base = |c: CaseId| match &r.cases[&c] {
        CaseResult::Static(s) => s.base_reaction,
        _ => panic!(),
    };
    let bx = base(applied.cases[0]);
    assert!(close(-bx[0], 250e3, 1e-9) && close(bx[5], 700e3, 1e-9), "{bx:?}");
    let by = base(applied.cases[1]);
    assert!(close(-by[1], 130e3, 1e-9) && close(by[5], -490e3, 1e-9), "{by:?}");

    // Accidental torsion on given forces: Mt = ±0.05·L·F (X: e = 0.25 m).
    def.torsion = TorsionMode::InPatterns;
    let out = seismic::compute(&m, &def, None).unwrap();
    assert!(close(out.direction(Direction::X).unwrap().forces[1].torsion, 150e3 * 0.25, 1e-12));
    // A storey that does not exist is refused with the storeys found.
    let bad = SeismicLoads::new(SeismicCode::UserForces(UserStoreyForces { rows: vec![UserStoreyForce { storey: "ROOF".into(), ..Default::default() }] }));
    let e = seismic::compute(&m, &bad, None).unwrap_err();
    assert!(e.contains("L1, L2"), "{e}");
}

/// Old files: a response spectrum case without rules writes no `rules` key,
/// a seismic definition without the new options writes none of them.
#[test]
fn new_keys_left_out_at_their_defaults() {
    let mut m = stick(&[(3.5, 10_000.0)], 0.0, 0.0, false);
    spectrum_case(&mut m, 0.2, &[0], SpectrumRules::default());
    m.seismic = Some(SeismicLoads::new(SeismicCode::Asce7_22(Asce7Elf::default())));
    let text = serde_json::to_string(&m).unwrap();
    assert!(!text.contains("rules") && !text.contains("spectrum_torsion") && !text.contains("generated"), "{text}");
    let rules = SpectrumRules::for_code(true);
    assert!(rules.scaling.is_some() && rules.torsion);
    let en = SpectrumRules::for_code(false);
    assert!(en.scaling.is_none() && en.torsion);
    let mut c = m.clone();
    spectrum_case(&mut c, 0.2, &[0, 1], rules);
    let back: Model = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
    assert_eq!(back, c);
}
