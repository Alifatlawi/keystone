//! Storey drift at the centre of mass, centres of rigidity of storeys
//! without a rigid diaphragm and rigid-floor forces in vertical section cuts,
//! against hand calculations and equilibrium.

use keystone_core::*;
use keystone_solver::post::section_cuts;
use keystone_solver::post::{FloorKind, StoreyResults};
use keystone_solver::*;

const E: f64 = 200.0e9;
const NU: f64 = 0.3;

fn material(m: &mut Model) -> MaterialId {
    m.materials.insert(Material {
        name: "M".into(),
        kind: MaterialKind::Other,
        e: E,
        nu: NU,
        alpha: 0.0,
        unit_weight: 0.0,
        unit_mass: 0.0,
        fy: 0.0,
        fu: 0.0,
        fc: 0.0,
        grade: None,
    })
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol, "{what}: {a:.9e} vs {b:.9e}");
}

fn static_of(r: &AnalysisResults, case: CaseId) -> &StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s,
        _ => panic!("not a static case"),
    }
}

fn storeys(m: &Model, r: &AnalysisResults) -> StoreyResults {
    let rigidity = storey_centres_of_rigidity(m).unwrap();
    post::storey_results(m, r, Some(&rigidity))
}

/// Column properties: I33 bends the column in X (local 2 = +X), I22 in Y.
const CORNERS: [[f64; 2]; 4] = [[0.0, 0.0], [8.0, 0.0], [8.0, 5.0], [0.0, 5.0]];
const I33: [f64; 4] = [1e-4, 2e-4, 1e-4, 0.5e-4];
const I22: [f64; 4] = [2e-4, 6e-4, 2e-4, 1e-4];
const J: f64 = 1e-6;

/// One storey of height `h` on four cantilever columns (fixed bases, no
/// beams), the tops tied by a rigid diaphragm when `rigid`; joint masses at
/// the tops. Returns the model, the tops and the storey.
fn one_storey(h: f64, rigid: bool, masses: [f64; 4]) -> (Model, Vec<JointId>) {
    let mut m = Model::new("storey");
    let mat = material(&mut m);
    let d = rigid.then(|| m.diaphragms.insert(Diaphragm { name: "D1".into() }));
    let mut tops = Vec::new();
    for k in 0..4 {
        let p = SectionProperties { area: 0.02, torsion: J, i33: I33[k], i22: I22[k], ..Default::default() };
        let s = m.sections.insert(FrameSection::new(format!("C{k}"), mat, SectionShape::General(p)));
        let b = m.add_joint([CORNERS[k][0], CORNERS[k][1], 0.0]);
        let t = m.add_joint([CORNERS[k][0], CORNERS[k][1], h]);
        m.joints[b].restraint = restraint::FIXED;
        m.joints[t].diaphragm = d;
        m.joints[t].mass = [masses[k], masses[k], 0.0, 0.0, 0.0, 0.0];
        m.add_frame(b, t, s);
        tops.push(t);
    }
    let mut st = Storey::new("S1", h, h);
    st.diaphragm = d;
    m.set_storeys(vec![st]);
    (m, tops)
}

/// Solves the 3 × 3 system K q = f.
fn solve3(k: [[f64; 3]; 3], f: [f64; 3]) -> [f64; 3] {
    let det = |a: [[f64; 3]; 3]| {
        a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1]) - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0]) + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0])
    };
    let d = det(k);
    std::array::from_fn(|c| {
        let mut a = k;
        for r in 0..3 {
            a[r][c] = f[r];
        }
        det(a) / d
    })
}

/// Rigid floor on four cantilever columns with an eccentric load: the
/// displacement and rotation of the centre of mass from the 3 × 3 storey
/// stiffness about the centre of mass (hand calculation):
/// K = Σ [[kx, 0, −kx·dy], [0, ky, ky·dx], [−kx·dy, ky·dx, kx·dy² + ky·dx² + GJ/h]],
/// dx = xi − xcm, dy = yi − ycm, kx = 3EI33/h³, ky = 3EI22/h³ (top rotations free).
#[test]
fn centre_of_mass_displacement_of_a_rigid_storey() {
    let h: f64 = 3.0;
    let masses = [2000.0, 1000.0, 3000.0, 1500.0];
    let (mut m, tops) = one_storey(h, true, masses);
    let (p, case) = m.add_pattern_with_case("L", PatternType::Other, 0.0);
    let (px, py) = (10e3, -4e3);
    m.add_joint_load(p, tops[2], [px, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.add_joint_load(p, tops[0], [0.0, py, 0.0, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let sr = storeys(&m, &r);
    // Centre of mass by hand.
    let mt: f64 = masses.iter().sum();
    let xc = (0..4).map(|k| masses[k] * CORNERS[k][0]).sum::<f64>() / mt;
    let yc = (0..4).map(|k| masses[k] * CORNERS[k][1]).sum::<f64>() / mt;
    let cm = sr.storeys[0].centre_of_mass.unwrap();
    close(cm[0], xc, 1e-12, "x of the centre of mass");
    close(cm[1], yc, 1e-12, "y of the centre of mass");
    assert_eq!(sr.storeys[0].drift_point, Some(([xc, yc], FloorKind::RigidDiaphragm)));
    // Storey stiffness about the centre of mass.
    let g = E / (2.0 * (1.0 + NU));
    let mut k = [[0.0; 3]; 3];
    for i in 0..4 {
        let (kx, ky) = (3.0 * E * I33[i] / h.powi(3), 3.0 * E * I22[i] / h.powi(3));
        let (dx, dy) = (CORNERS[i][0] - xc, CORNERS[i][1] - yc);
        k[0][0] += kx;
        k[1][1] += ky;
        k[0][2] -= kx * dy;
        k[1][2] += ky * dx;
        k[2][2] += kx * dy * dy + ky * dx * dx + g * J / h;
    }
    k[2][0] = k[0][2];
    k[2][1] = k[1][2];
    let mz = (CORNERS[0][0] - xc) * py - (CORNERS[2][1] - yc) * px;
    let [u, v, theta] = solve3(k, [px, py, mz]);
    eprintln!("centre of mass ({xc:.4}, {yc:.4}): hand u = {u:.6e}, v = {v:.6e}, θ = {theta:.6e}");
    let row = sr.rows_of(ResultSource::Case(case), "")[0];
    let d = row.cm_displacement.unwrap();
    eprintln!("program u = {:.6e}, v = {:.6e}, θ = {:.6e}", d[0], d[1], row.cm_rotation.unwrap());
    close(d[0], u, 1e-6 * u.abs(), "ux of the centre of mass");
    close(d[1], v, 1e-6 * v.abs(), "uy of the centre of mass");
    close(row.cm_rotation.unwrap(), theta, 1e-6 * theta.abs(), "rotation of the floor");
    // Fixed bases: the drift at the centre of mass is its displacement.
    let dr = row.cm_drift.unwrap();
    close(dr[0], u, 1e-6 * u.abs(), "drift X at the centre of mass");
    close(dr[1], v, 1e-6 * v.abs(), "drift Y at the centre of mass");
    close(row.cm_drift_ratio(h).unwrap()[0], u / h, 1e-6 * (u / h).abs(), "drift ratio");
    // Default storey stiffness: |V| / mean drift of the column lines.
    let mean = row.drift[0].unwrap().mean;
    close(row.stiffness[0].unwrap(), px.abs() / mean, 1e-6 * px.abs() / mean, "stiffness by the mean drift");
    // The centre-of-mass option: |V| / drift at the centre of mass.
    m.storey_stiffness = StoreyStiffnessBasis::CentreOfMassDrift;
    let sr = storeys(&m, &r);
    let row = sr.rows_of(ResultSource::Case(case), "")[0];
    close(row.stiffness[0].unwrap(), px.abs() / u.abs(), 1e-6 * px.abs() / u.abs(), "stiffness by the drift at the centre of mass");
    close(row.stiffness[1].unwrap(), py.abs() / v.abs(), 1e-6 * py.abs() / v.abs(), "stiffness Y by the drift at the centre of mass");
}

/// Two rigid floors on continuous columns, different masses per floor so the
/// centres of mass do not line up. Massless joints in each diaphragm at the
/// upper centre of mass (both floors) and at the lower centre of mass read
/// the floors' displacements there: the storey's centre-of-mass displacement
/// and its drift with the projection of the upper centre of mass; linear and
/// envelope combinations of the drift.
#[test]
fn drift_at_the_centre_of_mass_with_the_projection_of_the_upper_one() {
    let mut m = Model::new("two storeys");
    let mat = material(&mut m);
    let (h1, h2) = (4.0, 3.0);
    let d1 = m.diaphragms.insert(Diaphragm { name: "D1".into() });
    let d2 = m.diaphragms.insert(Diaphragm { name: "D2".into() });
    let masses = [[1000.0, 2000.0, 3000.0, 1000.0], [3000.0, 1000.0, 1000.0, 1000.0]];
    let mut floors = [Vec::new(), Vec::new()];
    for k in 0..4 {
        let p = SectionProperties { area: 0.02, torsion: J, i33: I33[k], i22: I22[k], ..Default::default() };
        let s = m.sections.insert(FrameSection::new(format!("C{k}"), mat, SectionShape::General(p)));
        let b = m.add_joint([CORNERS[k][0], CORNERS[k][1], 0.0]);
        let f1 = m.add_joint([CORNERS[k][0], CORNERS[k][1], h1]);
        let f2 = m.add_joint([CORNERS[k][0], CORNERS[k][1], h1 + h2]);
        m.joints[b].restraint = restraint::FIXED;
        m.joints[f1].diaphragm = Some(d1);
        m.joints[f2].diaphragm = Some(d2);
        m.joints[f1].mass = [masses[0][k], masses[0][k], 0.0, 0.0, 0.0, 0.0];
        m.joints[f2].mass = [masses[1][k], masses[1][k], 0.0, 0.0, 0.0, 0.0];
        m.add_frame(b, f1, s);
        m.add_frame(f1, f2, s);
        floors[0].push(f1);
        floors[1].push(f2);
    }
    let mut s1 = Storey::new("S1", h1, h1);
    s1.diaphragm = Some(d1);
    let mut s2 = Storey::new("S2", h1 + h2, h2);
    s2.diaphragm = Some(d2);
    m.set_storeys(vec![s1, s2]);
    let cm = |f: usize| -> [f64; 2] {
        let mt: f64 = masses[f].iter().sum();
        std::array::from_fn(|d| (0..4).map(|k| masses[f][k] * CORNERS[k][d]).sum::<f64>() / mt)
    };
    let (c1, c2) = (cm(0), cm(1));
    // Probe joints (no mass, no members) in the diaphragms.
    let probe = |m: &mut Model, c: [f64; 2], z: f64, d: DiaphragmId| {
        let j = m.add_joint([c[0], c[1], z]);
        m.joints[j].diaphragm = Some(d);
        j
    };
    let top = probe(&mut m, c2, h1 + h2, d2);
    let below = probe(&mut m, c2, h1, d1);
    let low = probe(&mut m, c1, h1, d1);
    let (pa, a) = m.add_pattern_with_case("A", PatternType::Other, 0.0);
    m.add_joint_load(pa, floors[1][2], [20e3, 5e3, 0.0, 0.0, 0.0, 0.0]);
    m.add_joint_load(pa, floors[0][0], [8e3, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let (pb, b) = m.add_pattern_with_case("B", PatternType::Other, 0.0);
    m.add_joint_load(pb, floors[1][3], [-6e3, 12e3, 0.0, 0.0, 0.0, 0.0]);
    let lin = m.add_combo("LIN", ComboType::LinearAdd, &[(ResultSource::Case(a), 1.2), (ResultSource::Case(b), -0.5)]);
    let env = m.add_combo("ENV", ComboType::Envelope, &[(ResultSource::Case(a), 1.0), (ResultSource::Case(b), 1.0)]);
    let r = analyze(&m).unwrap();
    let sr = storeys(&m, &r);
    let cmp = sr.storeys.iter().map(|s| s.centre_of_mass.unwrap()).collect::<Vec<_>>();
    close(cmp[0][0], c1[0], 1e-12, "x of the lower centre of mass");
    close(cmp[1][1], c2[1], 1e-12, "y of the upper centre of mass");
    let mut drifts = Vec::new();
    for case in [a, b] {
        let s = static_of(&r, case);
        let rows = sr.rows_of(ResultSource::Case(case), "");
        let u = |j: JointId, d: usize| s.displacements[&j][d];
        let scale = u(top, 0).abs().max(u(top, 1).abs());
        for d in 0..2 {
            close(rows[1].cm_displacement.unwrap()[d], u(top, d), 1e-9 * scale, "upper centre of mass = probe");
            close(rows[1].cm_drift.unwrap()[d], u(top, d) - u(below, d), 1e-9 * scale, "upper drift with the projected point");
            close(rows[0].cm_displacement.unwrap()[d], u(low, d), 1e-9 * scale, "lower centre of mass = probe");
            close(rows[0].cm_drift.unwrap()[d], u(low, d), 1e-9 * scale, "lower drift (fixed base)");
        }
        close(rows[1].cm_rotation.unwrap(), u(top, 5), 1e-9 * u(top, 5).abs(), "rotation of the upper floor");
        // Not the difference of the two centres of mass (they do not line up).
        let naive = u(top, 0) - u(low, 0);
        assert!((rows[1].cm_drift.unwrap()[0] - naive).abs() > 1e-6 * scale, "projection matters here");
        drifts.push(rows[1].cm_drift.unwrap());
    }
    // Combinations report Max and Min steps (equal for a linear one).
    let rl = sr.rows_of(ResultSource::Combo(lin), "Max");
    assert_eq!(rl.len(), 2);
    assert_eq!(rl[1].cm_drift, sr.rows_of(ResultSource::Combo(lin), "Min")[1].cm_drift);
    for d in 0..2 {
        let expect = 1.2 * drifts[0][d] - 0.5 * drifts[1][d];
        close(rl[1].cm_drift.unwrap()[d], expect, 1e-9 * expect.abs().max(1e-6), "linear combination of the drift");
    }
    let rmax = sr.rows_of(ResultSource::Combo(env), "Max");
    let rmin = sr.rows_of(ResultSource::Combo(env), "Min");
    for d in 0..2 {
        close(rmax[1].cm_drift.unwrap()[d], drifts[0][d].max(drifts[1][d]), 1e-12, "envelope max of the drift");
        close(rmin[1].cm_drift.unwrap()[d], drifts[0][d].min(drifts[1][d]), 1e-12, "envelope min of the drift");
    }
}

/// A storey without a diaphragm: its centre-of-mass displacement is the
/// mean of its joints' displacements weighted by their masses.
#[test]
fn centre_of_mass_displacement_of_a_flexible_storey() {
    let masses = [2000.0, 1000.0, 3000.0, 1500.0];
    let (mut m, tops) = one_storey(3.0, false, masses);
    let (p, case) = m.add_pattern_with_case("L", PatternType::Other, 0.0);
    for (k, &t) in tops.iter().enumerate() {
        m.add_joint_load(p, t, [1e3 * (k + 1) as f64, -2e3, 0.0, 0.0, 0.0, 0.0]);
    }
    let r = analyze(&m).unwrap();
    let sr = storeys(&m, &r);
    assert_eq!(sr.storeys[0].drift_point.unwrap().1, FloorKind::MassWeightedMean);
    let s = static_of(&r, case);
    let mt: f64 = masses.iter().sum();
    let row = sr.rows_of(ResultSource::Case(case), "")[0];
    for d in 0..2 {
        let expect = (0..4).map(|k| masses[k] * s.displacements[&tops[k]][d]).sum::<f64>() / mt;
        close(row.cm_displacement.unwrap()[d], expect, 1e-12 * expect.abs(), "mass-weighted mean");
        close(row.cm_drift.unwrap()[d], expect, 1e-12 * expect.abs(), "drift from the fixed base");
    }
    assert_eq!(row.cm_rotation, None, "no floor rotation without a rigid floor");
}

/// Centre of rigidity of a storey without a diaphragm: its floor is made
/// rigid for the calculation, giving Σk·x / Σk of the four cantilever columns
/// (k = 3EI/h³), the same as with a real diaphragm; the analysis results are
/// those of the flexible model.
#[test]
fn centre_of_rigidity_of_a_flexible_storey() {
    let h: f64 = 3.0;
    let ky: Vec<f64> = (0..4).map(|k| 3.0 * E * I22[k] / h.powi(3)).collect();
    let kx: Vec<f64> = (0..4).map(|k| 3.0 * E * I33[k] / h.powi(3)).collect();
    let x = (0..4).map(|k| ky[k] * CORNERS[k][0]).sum::<f64>() / ky.iter().sum::<f64>();
    let y = (0..4).map(|k| kx[k] * CORNERS[k][1]).sum::<f64>() / kx.iter().sum::<f64>();
    let (flexible, _) = one_storey(h, false, [1000.0; 4]);
    let cr = storey_centres_of_rigidity(&flexible).unwrap();
    assert_eq!(cr.len(), 1);
    assert_eq!(cr[0].basis, RigidityBasis::FloorMadeRigid);
    let c = cr[0].rigidity.centre.unwrap();
    eprintln!("flexible storey: centre of rigidity ({:.6}, {:.6}), hand Σk·x/Σk ({x:.6}, {y:.6})", c[0], c[1]);
    close(c[0], x, 1e-9 * 8.0, "x of the centre of rigidity");
    close(c[1], y, 1e-9 * 5.0, "y of the centre of rigidity");
    assert!(flexible.diaphragms.is_empty(), "the model is not changed");
    let (rigid, _) = one_storey(h, true, [1000.0; 4]);
    let cr_rigid = storey_centres_of_rigidity(&rigid).unwrap();
    assert_eq!(cr_rigid[0].basis, RigidityBasis::Diaphragm);
    let cd = cr_rigid[0].rigidity.centre.unwrap();
    close(c[0], cd[0], 1e-12 * 8.0, "same as with a diaphragm (x)");
    close(c[1], cd[1], 1e-12 * 5.0, "same as with a diaphragm (y)");
    // In the storey table.
    let mut m = flexible.clone();
    let (p, _) = m.add_pattern_with_case("L", PatternType::Other, 0.0);
    let t = m.joints.ids().nth(1).unwrap();
    m.add_joint_load(p, t, [1e3, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    let sr = storeys(&m, &r);
    assert_eq!(sr.storeys[0].rigidity_basis, Some(RigidityBasis::FloorMadeRigid));
    close(sr.storeys[0].centre_of_rigidity.unwrap()[0], x, 1e-9 * 8.0, "table x");
}

/// A two-storey frame without diaphragms (beams on the perimeter, columns
/// stiffer on one side): each storey's centre of rigidity with its floor made
/// rigid, the other floor flexible, equals that of the same model with a
/// diaphragm on that floor only; symmetric in Y, so y = 2.5.
#[test]
fn centres_of_rigidity_of_flexible_storeys_in_a_frame() {
    let mut m = Model::new("frame");
    let mat = material(&mut m);
    let beam = m.sections.insert(FrameSection::new("B", mat, SectionShape::General(SectionProperties { area: 0.01, torsion: 1e-6, i33: 1e-4, i22: 1e-5, ..Default::default() })));
    let col = |m: &mut Model, f: f64| {
        let p = SectionProperties { area: 0.02, torsion: 1e-6, i33: 1e-4 * f, i22: 1e-4 * f, ..Default::default() };
        m.sections.insert(FrameSection::new(format!("C{f}"), mat, SectionShape::General(p)))
    };
    let (weak, strong) = (col(&mut m, 1.0), col(&mut m, 3.0));
    let mut levels: Vec<Vec<JointId>> = Vec::new();
    for (l, z) in [0.0, 3.5, 7.0].iter().enumerate() {
        let js: Vec<JointId> = CORNERS.iter().map(|c| m.add_joint([c[0], c[1], *z])).collect();
        if l == 0 {
            for &j in &js {
                m.joints[j].restraint = restraint::FIXED;
            }
        } else {
            for k in 0..4 {
                let s = if CORNERS[k][0] > 4.0 { strong } else { weak };
                m.add_frame(levels[l - 1][k], js[k], s);
                m.add_frame(js[k], js[(k + 1) % 4], beam);
            }
        }
        levels.push(js);
    }
    m.set_storeys(vec![Storey::new("S1", 3.5, 3.5), Storey::new("S2", 7.0, 3.5)]);
    let cr = storey_centres_of_rigidity(&m).unwrap();
    assert_eq!(cr.len(), 2);
    for (k, c) in cr.iter().enumerate() {
        assert_eq!(c.basis, RigidityBasis::FloorMadeRigid);
        let mut with = m.clone();
        let d = with.diaphragms.insert(Diaphragm { name: "D".into() });
        for &j in &levels[k + 1] {
            with.joints[j].diaphragm = Some(d);
        }
        let reference = centres_of_rigidity(&with).unwrap();
        let (a, b) = (c.rigidity.centre.unwrap(), reference[0].centre.unwrap());
        eprintln!("storey {}: ({:.6}, {:.6})", k + 1, a[0], a[1]);
        close(a[0], b[0], 1e-12 * 8.0, "x as with a diaphragm on that floor");
        close(a[1], 2.5, 1e-9, "symmetric in Y");
        assert!(a[0] > 4.0, "towards the stiff columns");
    }
}

/// A vertical cut through a rigid roof between two column lines: the floor
/// passes the load across through the diaphragm. Four equal cantilever
/// columns, lateral loads P on the left line: each column takes P/2, so the
/// left side pushes the right with P (hand), and the cut equals the loads
/// plus the reactions on its side (equilibrium).
#[test]
fn vertical_cut_through_a_rigid_floor() {
    let h: f64 = 3.0;
    let mut m = Model::new("cut");
    let mat = material(&mut m);
    let s = m.sections.insert(FrameSection::new("C", mat, SectionShape::General(SectionProperties { area: 0.02, torsion: 1e-6, i33: 1e-4, i22: 1e-4, ..Default::default() })));
    let d = m.diaphragms.insert(Diaphragm { name: "Roof".into() });
    let mut tops = Vec::new();
    let mut bases = Vec::new();
    for c in CORNERS.iter().map(|c| [c[0] * 0.75, c[1]]) {
        let b = m.add_joint([c[0], c[1], 0.0]);
        let t = m.add_joint([c[0], c[1], h]);
        m.joints[b].restraint = restraint::FIXED;
        m.joints[t].diaphragm = Some(d);
        m.add_frame(b, t, s);
        tops.push(t);
        bases.push(b);
    }
    let p = 10e3;
    let (pat, case) = m.add_pattern_with_case("L", PatternType::Other, 0.0);
    m.add_joint_load(pat, tops[0], [p, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.add_joint_load(pat, tops[3], [p, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    // Plane x = 3, the left side (x < 3) summed: the force it exerts on the right.
    let cut = SectionCut { name: "V".into(), definition: CutDefinition::Plane { point: [3.0, 0.0, 0.0], normal: [1.0, 0.0, 0.0], negative: true, limit: None }, origin: CutOrigin::Point([3.0, 2.5, h]), axes: CutAxes::Global };
    let g = section_cuts::prepare(&m, &analysis_mesh(&m).unwrap(), &cut).unwrap();
    assert!(g.contributions.iter().all(|c| matches!(c, section_cuts::Contribution::Diaphragm { .. })), "only the floor crosses the cut");
    assert!(g.notes.iter().any(|n| n.contains("Diaphragm Roof")));
    let f = section_cuts::cut_forces(&m, &r, &g, ResultSource::Case(case)).unwrap().max;
    eprintln!("cut through the roof: {f:?}");
    close(f[0], p, 1e-9 * p, "the left side passes P to the right");
    close(f[1], 0.0, 1e-9 * p, "no force in Y");
    // Equilibrium of the left side: loads + reactions there, about the origin.
    let st = static_of(&r, case);
    let mut expect = [0.0; 6];
    let mut add = |pos: [f64; 3], fv: [f64; 6]| {
        let a = [pos[0] - 3.0, pos[1] - 2.5, pos[2] - h];
        for k in 0..3 {
            expect[k] += fv[k];
        }
        expect[3] += fv[3] + a[1] * fv[2] - a[2] * fv[1];
        expect[4] += fv[4] + a[2] * fv[0] - a[0] * fv[2];
        expect[5] += fv[5] + a[0] * fv[1] - a[1] * fv[0];
    };
    for &j in &[tops[0], tops[3]] {
        add(m.joints[j].position, [p, 0.0, 0.0, 0.0, 0.0, 0.0]);
    }
    for &j in &[bases[0], bases[3]] {
        add(m.joints[j].position, st.reactions[&j]);
    }
    for k in 0..6 {
        close(f[k], expect[k], 1e-8 * p * h, &format!("equilibrium component {k}"));
    }
}

/// The same with a slab meshed on the roof (mesh joints in the diaphragm),
/// unequal columns and an eccentric load; the cut lies on mesh lines, so
/// the slab elements on its side add their exact nodal forces: the cut
/// equals the loads plus reactions on its side.
#[test]
fn vertical_cut_through_a_meshed_rigid_slab() {
    let h: f64 = 3.0;
    let mut m = Model::new("slab");
    let mat = material(&mut m);
    let d = m.diaphragms.insert(Diaphragm { name: "Roof".into() });
    let ss = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, 0.2));
    let mut tops = Vec::new();
    let mut bases = Vec::new();
    for (k, c) in CORNERS.iter().enumerate() {
        let p = SectionProperties { area: 0.02, torsion: J, i33: I33[k], i22: I22[k], ..Default::default() };
        let s = m.sections.insert(FrameSection::new(format!("C{k}"), mat, SectionShape::General(p)));
        let b = m.add_joint([c[0], c[1], 0.0]);
        let t = m.add_joint([c[0], c[1], h]);
        m.joints[b].restraint = restraint::FIXED;
        m.joints[t].diaphragm = Some(d);
        m.add_frame(b, t, s);
        tops.push(t);
        bases.push(b);
    }
    let area = m.add_area(tops.clone(), ss);
    m.areas[area].mesh = Some(AreaMesh { method: MeshMethod::MaxSize { size: 1.0 }, restrain_edges: false });
    let (pat, case) = m.add_pattern_with_case("L", PatternType::Other, 0.0);
    m.add_joint_load(pat, tops[0], [12e3, 3e3, 0.0, 0.0, 0.0, 0.0]);
    m.add_joint_load(pat, tops[2], [0.0, -5e3, 0.0, 0.0, 0.0, 0.0]);
    let r = analyze(&m).unwrap();
    assert!(static_of(&r, case).diaphragm_forces.keys().any(|k| matches!(k, MeshNodeId::Generated(_))), "mesh joints are in the diaphragm");
    let cut = SectionCut { name: "V".into(), definition: CutDefinition::Plane { point: [3.0, 0.0, 0.0], normal: [1.0, 0.0, 0.0], negative: true, limit: None }, origin: CutOrigin::Point([3.0, 2.5, h]), axes: CutAxes::Global };
    let g = section_cuts::prepare(&m, &analysis_mesh(&m).unwrap(), &cut).unwrap();
    assert!(g.contributions.iter().any(|c| matches!(c, section_cuts::Contribution::Diaphragm { node: MeshNodeId::Generated(_), .. })));
    let f = section_cuts::cut_forces(&m, &r, &g, ResultSource::Case(case)).unwrap().max;
    let st = static_of(&r, case);
    let mut expect = [0.0; 6];
    let mut add = |pos: [f64; 3], fv: [f64; 6]| {
        let a = [pos[0] - 3.0, pos[1] - 2.5, pos[2] - h];
        for k in 0..3 {
            expect[k] += fv[k];
        }
        expect[3] += fv[3] + a[1] * fv[2] - a[2] * fv[1];
        expect[4] += fv[4] + a[2] * fv[0] - a[0] * fv[2];
        expect[5] += fv[5] + a[0] * fv[1] - a[1] * fv[0];
    };
    add(m.joints[tops[0]].position, [12e3, 3e3, 0.0, 0.0, 0.0, 0.0]);
    for &j in &[bases[0], bases[3]] {
        add(m.joints[j].position, st.reactions[&j]);
    }
    eprintln!("meshed slab cut {f:?}, expected {expect:?}");
    for k in 0..6 {
        close(f[k], expect[k], 1e-6 * 12e3 * h, &format!("equilibrium component {k}"));
    }
}

/// Response spectrum: the centre-of-mass displacement is combined mode by
/// mode, so it equals the spectrum displacement of a joint placed at the
/// centre of mass in the rigid floor (verification building, floors made
/// diaphragms).
#[test]
fn spectrum_centre_of_mass_displacement_equals_a_joint_there() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../verification/building.ksm")).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut m: Model = serde_json::from_value(doc["model"].clone()).unwrap();
    let g = keystone_core::model::storeys::generate(&m, &StoreySource::GridZ, None).unwrap();
    m.set_storeys(g.storeys);
    let levels: Vec<(StoreyId, f64)> = m.storeys_bottom_up().into_iter().map(|(id, s)| (id, s.elevation)).collect();
    for (id, z) in &levels {
        let d = m.diaphragms.insert(Diaphragm { name: format!("D{z}") });
        let ids: Vec<JointId> = m.joints.iter().filter(|(_, j)| (j.position[2] - z).abs() < 1e-6).map(|(id, _)| id).collect();
        for j in ids {
            m.joints[j].diaphragm = Some(d);
        }
        m.storeys.get_mut(*id).unwrap().diaphragm = Some(d);
    }
    let r = analyze(&m).unwrap();
    let sr = storeys(&m, &r);
    // Probes at each centre of mass (massless: the analysis does not change).
    let mut probes = Vec::new();
    for (k, (id, z)) in levels.iter().enumerate() {
        let c = sr.storeys[k].centre_of_mass.unwrap();
        let j = m.add_joint([c[0], c[1], *z]);
        m.joints[j].diaphragm = m.storeys[*id].diaphragm;
        probes.push(j);
    }
    let r = analyze(&m).unwrap();
    let sr = storeys(&m, &r);
    let rsx = m.cases.find("RSX").unwrap();
    let peak = &r.spectrum(rsx).unwrap().max;
    let rows = sr.rows_of(ResultSource::Case(rsx), "Max");
    assert_eq!(rows.len(), levels.len());
    for (k, row) in rows.iter().enumerate() {
        let u = peak.displacements[&probes[k]];
        let cm = row.cm_displacement.unwrap();
        eprintln!("storey {}: RS ux at the centre of mass {:.6e}, joint there {:.6e}", k + 1, cm[0], u[0]);
        close(cm[0], u[0], 1e-9 * u[0].abs(), "RS ux at the centre of mass");
        close(cm[1], u[1], 1e-9 * u[0].abs(), "RS uy at the centre of mass");
        assert!(row.cm_drift.unwrap()[0] > 0.0);
        // Combined after the difference: not more than the sum of the peaks.
        let below = if k == 0 { 0.0 } else { rows[k - 1].cm_displacement.unwrap()[0] };
        assert!(row.cm_drift.unwrap()[0] <= cm[0] + below + 1e-12);
    }
}
