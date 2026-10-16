//! Frames with Section Designer sections: unsymmetric bending about the
//! principal axes against hand calculations with the full inertia tensor.
//!
//! For a section with second moments I_y = ∫y² (I33), I_z = ∫z² (I22) and
//! product I_yz = ∫y·z (I23) about the centroid, the deflection of a
//! cantilever (Euler–Bernoulli) under a tip force F = (F2, F3) in the local
//! axes is δ = L³/(3E)·I⁻¹·F with
//! I⁻¹ = [[I_z, −I_yz], [−I_yz, I_y]] / (I_y·I_z − I_yz²);
//! under a uniform load q it is q·L⁴/(8E)·I⁻¹ at the tip and
//! q·x²·(6L² − 4Lx + x²)/(24E)·I⁻¹ along it. Shear deformation is switched
//! off with the shear-area modifiers so the hand values are exact. A
//! load along a principal axis deflects along it only, and a doubly symmetric
//! designed section analyses like the parametric shape.

use keystone_core::properties::designer::{DesignPart, DesignedProperties, DesignedSection};
use keystone_core::*;
use keystone_solver::*;

const E: f64 = 200.0e9;
const NO_SHEAR: PropertyModifiers = PropertyModifiers { as2: 0.0, as3: 0.0, ..PropertyModifiers::ONE };

fn steel(m: &mut Model) -> MaterialId {
    m.materials.insert(Material { e: E, unit_mass: 0.0, unit_weight: 0.0, ..Material::steel("S", 355e6, 490e6) })
}

/// An unequal angle L 150 × 90 × 10 (no radii) drawn as a polygon.
fn angle() -> DesignedSection {
    let mm = 1e-3;
    let pts = [[0.0, 0.0], [150.0, 0.0], [150.0, 10.0], [10.0, 10.0], [10.0, 90.0], [0.0, 90.0]];
    DesignedSection { parts: vec![DesignPart::polygon(pts.iter().map(|p| [p[0] * mm, p[1] * mm]).collect())], ..Default::default() }
}

fn static_result(r: &AnalysisResults, case: CaseId) -> StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s.clone(),
        _ => panic!("not static"),
    }
}

/// Cantilever along X (local 2 = +Z, local 3 = −Y) of length `l` with
/// `section`, loaded by `load`; returns the model, the tip joint, the frame
/// and the case.
fn cantilever(section: DesignedSection, l: f64, load: impl Fn(&mut Model, PatternId, JointId, FrameId)) -> (Model, JointId, FrameId, CaseId) {
    let mut m = Model::new("designed");
    let mat = steel(&mut m);
    let mut d = section;
    m.compute_designed(mat, &mut d, true).unwrap();
    let s = m.sections.insert(FrameSection { modifiers: NO_SHEAR, ..FrameSection::new("D", mat, SectionShape::Designed(Box::new(d))) });
    let a = m.add_joint([0.0; 3]);
    let b = m.add_joint([l, 0.0, 0.0]);
    let f = m.add_frame(a, b, s);
    m.joints[a].restraint = restraint::FIXED;
    let (pat, case) = m.add_pattern_with_case("P", PatternType::Other, 0.0);
    load(&mut m, pat, b, f);
    (m, b, f, case)
}

fn inverse(p: &DesignedProperties) -> [[f64; 2]; 2] {
    let d = p.i33 * p.i22 - p.i23 * p.i23;
    [[p.i22 / d, -p.i23 / d], [-p.i23 / d, p.i33 / d]]
}

fn close(a: f64, b: f64, rel: f64, what: &str) {
    assert!((a - b).abs() <= rel * b.abs().max(1e-12), "{what}: {a:.9e} vs {b:.9e}");
}

/// Local (2, 3) components of a global translation of a member along X.
fn local(u: [f64; 3]) -> [f64; 2] {
    [u[2], -u[1]]
}

#[test]
fn angle_cantilever_tip_force_deflects_out_of_plane() {
    let (l, p) = (3.0, 10.0e3);
    let (m, tip, f, case) = cantilever(angle(), l, |m, pat, j, _| m.add_joint_load(pat, j, [0.0, 0.0, -p, 0.0, 0.0, 0.0]));
    let props = match &m.sections.iter().next().unwrap().1.shape {
        SectionShape::Designed(d) => d.computed.clone(),
        _ => unreachable!(),
    };
    assert!(props.i23.abs() > 0.1 * props.i22, "an unequal angle has a product of inertia");
    let r = static_result(&analyze(&m).unwrap(), case);
    let u = r.displacements[&tip];
    let inv = inverse(&props);
    let k = l.powi(3) / (3.0 * E);
    // F2 = −P (gravity on a member along X), F3 = 0.
    let expect = [k * inv[0][0] * -p, k * inv[1][0] * -p];
    let got = local([u[0], u[1], u[2]]);
    close(got[0], expect[0], 1e-9, "δ2");
    close(got[1], expect[1], 1e-9, "δ3 (the angle deflects sideways)");
    // The end forces stay in the local axes: M3 = −P·L at the support, no M2.
    let fr = &r.frames[&f];
    let m0 = fr.forces[0];
    close(m0[5], -p * l, 1e-9, "M3 at the support");
    assert!(m0[4].abs() < 1e-6 * p * l, "M2 = {}", m0[4]);
    // Deflections along the member follow the same tensor (x = L/2).
    let i = fr.stations.iter().position(|&x| (x - l / 2.0).abs() < 1e-9).expect("a mid station");
    let x = l / 2.0;
    let shape = x * x * (3.0 * l - x) / (6.0 * E);
    let mid = local(fr.deflections[i]);
    close(mid[0], shape * inv[0][0] * -p, 1e-3, "δ2 at mid-length");
    close(mid[1], shape * inv[1][0] * -p, 1e-3, "δ3 at mid-length");
}

#[test]
fn angle_cantilever_uniform_load_through_the_principal_axes() {
    let (l, q) = (2.5, 4.0e3);
    let (m, tip, f, case) = cantilever(angle(), l, |m, pat, _, f| m.add_frame_load(pat, f, FrameLoadKind::uniform(LoadDirection::Local3, q)));
    let props = match &m.sections.iter().next().unwrap().1.shape {
        SectionShape::Designed(d) => d.computed.clone(),
        _ => unreachable!(),
    };
    let r = static_result(&analyze(&m).unwrap(), case);
    let inv = inverse(&props);
    let k = l.powi(4) / (8.0 * E);
    let got = local(r.displacements[&tip][..3].try_into().unwrap());
    close(got[0], k * inv[0][1] * q, 1e-9, "δ2 under a load along 3");
    close(got[1], k * inv[1][1] * q, 1e-9, "δ3");
    // Support moment about 2 from the load along 3: M2 = q·L²/2 (sign as the solver's convention).
    let m2 = r.frames[&f].forces[0][4];
    close(m2.abs(), q * l * l / 2.0, 1e-9, "|M2| at the support");
    let x = l / 2.0;
    let fr = &r.frames[&f];
    let i = fr.stations.iter().position(|&s| (s - x).abs() < 1e-9).expect("a mid station");
    let shape = x * x * (6.0 * l * l - 4.0 * l * x + x * x) / (24.0 * E);
    let mid = local(fr.deflections[i]);
    close(mid[0], shape * inv[0][1] * q, 1e-3, "δ2 at mid-length");
    close(mid[1], shape * inv[1][1] * q, 1e-3, "δ3 at mid-length");
}

#[test]
fn load_along_a_principal_axis_deflects_along_it() {
    // A 100 × 50 rectangle turned 30°: principal axis 2' at −30° from 2.
    let mut part = DesignPart::rectangle([0.0, 0.0], 0.1, 0.05);
    part.rotate(30.0, [0.0, 0.0]);
    let d = DesignedSection { parts: vec![part], ..Default::default() };
    let (l, p) = (2.0, 1.0e3);
    let a = (-30f64).to_radians();
    // Unit vector of 2' in local (2, 3) and in global (member along X: 2 = Z, 3 = −Y).
    let (c, s) = (a.cos(), a.sin());
    let (m, tip, _, case) = cantilever(d, l, |m, pat, j, _| m.add_joint_load(pat, j, [0.0, -p * s, p * c, 0.0, 0.0, 0.0]));
    let r = static_result(&analyze(&m).unwrap(), case);
    let u = local(r.displacements[&tip][..3].try_into().unwrap());
    let along = u[0] * c + u[1] * s;
    let across = -u[0] * s + u[1] * c;
    let i = 0.05 * 0.1f64.powi(3) / 12.0;
    close(along, p * l.powi(3) / (3.0 * E * i), 1e-9, "deflection along 2'");
    assert!(across.abs() < 1e-9 * along.abs(), "no deflection across: {across}");
}

#[test]
fn symmetric_designed_section_analyses_like_the_parametric_shape() {
    let (l, p) = (4.0, 5.0e3);
    let shape = SectionShape::ISection { depth: 0.3, flange_width: 0.15, flange_thickness: 0.0107, web_thickness: 0.0071, root_radius: 0.0 };
    let (m, tip, _, case) = cantilever(DesignedSection::from_shape(shape.clone()), l, |m, pat, j, _| {
        m.add_joint_load(pat, j, [0.0, 2.0 * p, -p, 0.0, 0.0, 0.0])
    });
    let r = static_result(&analyze(&m).unwrap(), case);
    let mut m2 = m.clone();
    let id = m2.sections.ids().next().unwrap();
    m2.sections[id].shape = shape;
    let r2 = static_result(&analyze(&m2).unwrap(), case);
    for k in 0..3 {
        let (a, b) = (r.displacements[&tip][k], r2.displacements[&tip][k]);
        assert!((a - b).abs() <= 1e-9 * b.abs().max(1e-9), "u{k}: {a} vs {b}");
    }
}
