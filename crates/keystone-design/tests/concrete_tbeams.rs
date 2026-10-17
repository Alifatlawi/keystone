//! T- and L-beams (ACI 318-19 6.3.2, 22.2; EN 1992-1-1 5.3.2.1, 6.1, 9.2.1.1)
//! against published worked examples:
//!
//! * Wang, Salmon, Pincheira, Parra-Montesinos, *Reinforced Concrete Design*,
//!   8th ed. (2017), Examples 4.4.1 and 4.4.5, as worked in StructurePoint's
//!   "Flexural Strength of Flanged Reinforced Concrete Beam (T-Beam Section) -
//!   ACI 318-14" (2021) and "Moment Strength of Flanged Reinforced Concrete
//!   Beam (ACI 318-14)" (2021); the flexural clauses are unchanged in 318-19;
//! * StructurePoint, "One-Way Wide Module (Skip Joist) Concrete Floor System
//!   Design (ACI 318-14)", spBeam v10.00 (2026), positive-moment T-beam design;
//! * JRC, *Eurocode 2: Background & Applications, Design of Concrete
//!   Buildings, Worked Examples*, EUR 26566 (2014), 3.2.1.1 (effective width,
//!   axis 2) and 3.2.3.1 (bending reinforcement, axis B).

use keystone_core::{Model, ResultSource, SectionShape, ShellKind, ShellSection, templates};
use keystone_design::concrete::aci318::beam::{CompressionFlange, design_flexure_tee, flexural_strength};
use keystone_design::concrete::aci318::{ConcreteDesignParams, ConcreteDesignSettings, ConcreteMaterial, FlangeInput};
use keystone_design::concrete::en1992::beam::{design_flexure_tee as ec2_design_tee, moment_resistance, tension_zone_width};
use keystone_design::concrete::en1992::{Ec2Material, Ec2Ndp};
use keystone_design::concrete::flange::{FlangeSide, FlangeSource, SlabFlange, slab_flange};

const IN: f64 = 0.0254;
const PSI: f64 = 6_894.757_293_168;
const KIP_FT: f64 = 4_448.221_615_26 * 0.3048;

fn close(actual: f64, expected: f64, rel: f64, what: &str) {
    assert!((actual - expected).abs() <= rel * expected.abs(), "{what}: got {actual}, expected {expected} (rel. tol {rel})");
}

fn aci_mat(fc_psi: f64) -> ConcreteMaterial {
    ConcreteMaterial::new(fc_psi * PSI, 25.0e9, 60_000.0 * PSI, 60_000.0 * PSI, 1.0)
}

fn flange(sides: [Option<FlangeSide>; 2], hf: f64) -> SlabFlange {
    SlabFlange { thickness: hf, sides, source: FlangeSource::Slab(vec!["S".into()]), notes: Vec::new() }
}

#[test]
fn wang_salmon_4_4_1_effective_width_and_strength() {
    // bw = 13 in, slab 4.5 in, webs 13 ft apart (sw = 156 − 13 = 143 in),
    // span 24 ft between 28 in columns: ℓn = 288 − 28 = 260 in.
    // be = 13 + 2·min(8·4.5, 143/2, 260/8) = 13 + 2·32.5 = 78 in (published 78 in).
    let side = Some(FlangeSide { clear: 143.0 * IN, to_web: true });
    let fl = flange([side, side], 4.5 * IN);
    let be = fl.aci_width(13.0 * IN, 260.0 * IN);
    close(be / IN, 78.0, 1e-12, "be");
    // 8 #8 (6.32 in²) at d = 25 in, h = 28.5 in, f'c = 4500 psi, fy = 60 ksi:
    // a = 1.27 in < hf, φMn = 693 kip-ft (Wang & Salmon 693.00, spBeam 692.93).
    let mat = aci_mat(4500.0);
    let cf = CompressionFlange { width: be, thickness: 4.5 * IN };
    let cap = flexural_strength(13.0 * IN, Some(cf), 28.5 * IN, 25.0 * IN, 6.32 * IN * IN, 2.5 * IN, 0.0, &mat);
    close(cap.a / IN, 1.27, 2e-3, "a");
    assert_eq!(cap.phi, 0.9);
    close(cap.phi_mn / KIP_FT, 692.93, 2e-4, "φMn");
    // The design gives back the steel for that moment.
    let d = design_flexure_tee(13.0 * IN, cf, 25.0 * IN, 2.5 * IN, cap.phi_mn, &mat, true, 0.04);
    close(d.as_required / (IN * IN), 6.32, 1e-6, "As for φMn");
    assert!(!d.doubly && d.failure.is_none());
}

#[test]
fn wang_salmon_4_4_5_flanged_section_with_compression_steel() {
    // Isolated T: bf = 30 in, bw = 14 in, hf = 5 in, h = 40 in, d = 34.89 in;
    // 9 #11 (14.04 in²), 5 #8 (3.95 in²) at 2.5 in; f'c = 4000 psi, fy = 60 ksi.
    // a = 7.27 in > hf (T behaviour), Mn = 2240.1 kip-ft, φMn = 2016.1 kip-ft
    // (hand calculation of the example; spBeam 2016.35). The compression steel
    // yields (ε's = 0.00212 > 0.00207) and displaces 0.85·f'c.
    let mat = aci_mat(4000.0);
    let cf = CompressionFlange { width: 30.0 * IN, thickness: 5.0 * IN };
    let cap = flexural_strength(14.0 * IN, Some(cf), 40.0 * IN, 34.89 * IN, 14.04 * IN * IN, 2.5 * IN, 3.95 * IN * IN, &mat);
    close(cap.a / IN, 7.27, 3e-3, "a");
    close(cap.mn / KIP_FT, 2240.1, 5e-4, "Mn");
    assert_eq!(cap.phi, 0.9);
    close(cap.phi_mn / KIP_FT, 2016.1, 5e-4, "φMn");
}

#[test]
fn structurepoint_skip_joist_positive_moment() {
    // Mu = 98.07 ft-kips, be = 72 in, d = 18.69 in, f'c = 5000 psi, fy = 60 ksi:
    // As = 1.173 in², a = 0.230 in (< hf = 5 in) — published, by iteration on jd.
    let mat = aci_mat(5000.0);
    let cf = CompressionFlange { width: 72.0 * IN, thickness: 5.0 * IN };
    let d = design_flexure_tee(7.34 * IN, cf, 18.69 * IN, 2.0 * IN, 98.07 * KIP_FT, &mat, true, 0.04);
    close(d.as_strength / (IN * IN), 1.173, 2e-3, "As");
    close(d.c * mat.beta1 / IN, 0.230, 5e-3, "a");
}

#[test]
fn aci_tee_design_with_the_web_in_compression_round_trips() {
    // a > hf: overhangs plus web; the strength of the designed steel equals Mu.
    let mat = ConcreteMaterial::new(28.0e6, 25.0e9, 420.0e6, 420.0e6, 1.0);
    let cf = CompressionFlange { width: 0.9, thickness: 0.08 };
    let (bw, d) = (0.30, 0.54);
    let mu = 1000.0e3;
    let des = design_flexure_tee(bw, cf, d, 0.06, mu, &mat, true, 0.04);
    assert!(!des.doubly && des.failure.is_none(), "{des:?}");
    // Hand: φMn,f = 0.9·0.85·28·0.9·0.08·(0.54 − 0.04) = 771.1 kN·m < Mu;
    // Cf = 0.85·28·0.6·0.08 = 1.1424 MN; Mnw = 1000/0.9 − 1142.4·0.50 = 539.91 kN·m;
    // a = 0.54 − √(0.54² − 2·0.53991/(0.85·28·0.3)) = 0.16535 m (hf < a < a,tc = 0.17 m);
    // As = (1.1424 + 0.85·28·0.3·0.16535)/420 = 5530.9 mm².
    let mnw = mu / 0.9 - 0.85 * 28.0e6 * 0.6 * 0.08 * 0.50;
    let a = d - (d * d - 2.0 * mnw / (0.85 * 28.0e6 * bw)).sqrt();
    close(des.as_strength, (0.85 * 28.0e6 * 0.6 * 0.08 + 0.85 * 28.0e6 * bw * a) / 420.0e6, 1e-12, "As");
    close(des.as_strength * 1e6, 5530.9, 1e-4, "As hand");
    let cap = flexural_strength(bw, Some(cf), 0.6, d, des.as_strength, 0.06, 0.0, &mat);
    close(cap.phi_mn, mu, 1e-6, "φMn of the designed steel");
}

#[test]
fn jrc_effective_width_axis_2() {
    // Webs 250 mm, half clear distance b1 = 2875 mm on both sides; span 7125 mm.
    // Mid-span of an end span, l0 = 0.85·l1: beff,1 = 0.2·2875 + 0.1·6056 = 1181 mm,
    // beff = 2·1181 + 250 = 2611 mm (published 2611 mm).
    let side = Some(FlangeSide { clear: 5.75, to_web: true });
    let fl = flange([side, side], 0.18);
    close(fl.ec2_width(0.25, Some(0.85 * 7.125)) * 1e3, 2611.25, 1e-6, "beff mid-span");
    // Over the support, l0 = 0.30·l: 0.2·2875 + 0.1·2137.5 = 789 mm exceeds 0.2·l0 = 427.5 mm
    // (5.7a), so beff,i = 427.5 mm and beff = 1105 mm. (The report gives 1828 mm,
    // without the 0.2·l0 limit of expression (5.7a).)
    close(fl.ec2_width(0.25, Some(0.30 * 7.125)) * 1e3, 1105.0, 1e-9, "beff support");
    // Without l0 (hogging region not closed) the upper bound beff,i = bi.
    close(fl.ec2_width(0.25, None), 0.25 + 2.0 * 2.875, 1e-12, "upper bound");
}

#[test]
fn jrc_axis_b_mid_span_reinforcement() {
    // MEd = 177.2 kN·m, beff = 2695 mm, bw = 250 mm, d = 375 mm, C25/30, B500:
    // μ = 0.0287, z = 0.98·d from the design chart, As = 1108 mm² (published).
    // Exact rectangular block: x = 16.68 mm (λx < hf), z = 369.66 mm, As = 1102.5 mm².
    let ndp = Ec2Ndp::default();
    let mat = Ec2Material::new(25.0e6, 31.0e9, 500.0e6, 500.0e6, &ndp);
    let fl = CompressionFlange { width: 2.695, thickness: 0.05 };
    let des = ec2_design_tee(0.25, fl, 0.425, 0.375, 0.04, 177.2e3, &mat, &ndp);
    close(des.as_strength * 1e6, 1108.0, 6e-3, "As (published, chart)");
    close(des.as_strength * 1e6, 1102.5, 1e-3, "As (exact)");
}

#[test]
fn ec2_tee_design_with_the_web_in_compression_round_trips() {
    let ndp = Ec2Ndp::default();
    let mat = Ec2Material::new(30.0e6, 33.0e9, 500.0e6, 500.0e6, &ndp);
    let fl = CompressionFlange { width: 1.0, thickness: 0.12 };
    let (bw, h, d) = (0.30, 0.70, 0.64);
    let m_ed = 1500.0e3;
    let des = ec2_design_tee(bw, fl, h, d, 0.05, m_ed, &mat, &ndp);
    assert!(!des.doubly && des.failure.is_none(), "{des:?}");
    // Hand: Mf = 20·1.0·0.12·0.58 = 1392 kN·m < MEd; Ff = 20·0.7·0.12 = 1.68 MN;
    // μw = (1.5 − 1.68·0.58)/(0.3·0.64²·20) = 0.213867; λx = 0.64·(1 − √(1 − 0.427734)) = 0.15585 m > hf;
    // x = 0.1948 m < 0.45·d; As = (1.68 + 20·0.3·0.15585)/434.78 = 6014.7 mm².
    let mu_w = (m_ed - 20.0e6 * 0.7 * 0.12 * 0.58) / (bw * d * d * 20.0e6);
    let a = d * (1.0 - (1.0 - 2.0 * mu_w).sqrt());
    close(des.as_strength, (20.0e6 * 0.7 * 0.12 + 20.0e6 * bw * a) / mat.fyd, 1e-12, "As");
    close(des.as_strength * 1e6, 6014.7, 1e-4, "As hand");
    let (_, _, _, _, m_rd) = moment_resistance(bw, Some(fl), h, d, des.as_strength, 0.05, 0.0, &mat);
    close(m_rd, m_ed, 1e-6, "MRd of the designed steel");
}

#[test]
fn tension_zone_mean_width() {
    // T 1500 × 150 flange on a 300 × 600 web: centroid 0.1875 m below the top
    // (A = 0.225 + 0.135 = 0.36 m², Σ A·y = 0.016875 + 0.050625 = 0.0675 m³);
    // tension zone above it: (1.5·0.15 + 0.3·0.0375)/0.1875 = 1.26 m.
    close(tension_zone_width(0.3, 0.6, 1.5, 0.15), 1.26, 1e-12, "bt");
}

/// Two parallel 300 × 600 beams 4 m apart under a 150 mm slab that overhangs
/// the second beam by 1 m: the first is an L-beam, the second a T-beam.
fn slab_model() -> (Model, [keystone_core::FrameId; 2]) {
    let mut m = templates::continuous_beam(&[8.0]);
    let conc = m.materials.find("CONC").unwrap();
    let beam = m.sections.find("BEAM").unwrap();
    m.sections[beam].material = conc;
    m.sections[beam].shape = SectionShape::Rectangle { depth: 0.6, width: 0.3 };
    let f0 = m.frames.first_id().unwrap();
    let (a, b) = (m.frames[f0].joint_i, m.frames[f0].joint_j);
    let j = |m: &mut Model, x: f64, y: f64| m.add_joint([x, y, 0.0]);
    let (c, d) = (j(&mut m, 8.0, 4.0), j(&mut m, 0.0, 4.0));
    let (e, f) = (j(&mut m, 8.0, 5.0), j(&mut m, 0.0, 5.0));
    let f1 = m.add_frame(d, c, beam);
    let slab = m.shell_sections.insert(ShellSection::new("SLAB", conc, ShellKind::Shell, 0.15));
    m.add_area(vec![a, b, c, d], slab);
    m.add_area(vec![d, c, e, f], slab);
    (m, [f0, f1])
}

#[test]
fn flange_from_the_slab_areas() {
    let (m, [f0, f1]) = slab_model();
    let l = slab_flange(&m, f0, 0.3, 0.6).unwrap().expect("flange");
    assert!(l.one_sided());
    assert_eq!(l.thickness, 0.15);
    let side = l.sides.iter().flatten().next().unwrap();
    // To the next web: 4 − 0.15 − 0.15 = 3.7 m; available overhang sw/2 = 1.85 m.
    assert!(side.to_web);
    close(side.clear, 3.7, 1e-12, "sw");
    // ACI, one side: min(6·0.15, 1.85, 8/12) = 0.6667 → be = 0.9667 m.
    close(l.aci_width(0.3, 8.0), 0.3 + 8.0 / 12.0, 1e-12, "be L-beam");
    let t = slab_flange(&m, f1, 0.3, 0.6).unwrap().expect("flange");
    assert!(!t.one_sided());
    let free = t.sides.iter().flatten().find(|s| !s.to_web).unwrap();
    close(free.clear, 0.85, 1e-12, "free overhang");
    // ACI, both sides: min(1.2, 1.85, 1.0) + min(1.2, 0.85, 1.0) = 1.85 → be = 2.15 m.
    close(t.aci_width(0.3, 8.0), 0.3 + 1.0 + 0.85, 1e-12, "be T-beam");
    if let FlangeSource::Slab(names) = &t.source {
        assert_eq!(names.len(), 2);
    }
}

#[test]
fn designed_tee_uses_the_slab_flange_and_rectangles_are_unchanged() {
    let (mut m, [f0, _]) = slab_model();
    let dead = m.patterns.find("DEAD").unwrap();
    m.patterns[dead].self_weight = 0.0;
    m.options.output_stations = 9;
    let source = ResultSource::Case(m.cases.find("DEAD").unwrap());
    let results = keystone_solver::analyze(&m).unwrap();
    let rect = ConcreteDesignParams::default();
    let tee = ConcreteDesignParams { flange: FlangeInput::FromSlab, ..rect };
    let d_rect = keystone_design::concrete::aci318::design_frame(&m, f0, &results, &[source], &rect);
    let d_tee = keystone_design::concrete::aci318::design_frame(&m, f0, &results, &[source], &tee);
    let (br, bt) = (d_rect.beam.as_ref().unwrap(), d_tee.beam.as_ref().unwrap());
    assert!(br.flange.is_none());
    let [be, hf] = bt.flange.unwrap();
    close(be, 0.3 + 8.0 / 12.0, 1e-12, "be");
    assert_eq!(hf, 0.15);
    // At every sagging station the T needs no more steel than the rectangle,
    // and equals the T design of the station's moment.
    let mat = d_tee.material.unwrap();
    for (sr, st) in br.stations.iter().zip(&bt.stations) {
        if let Some(p) = &st.positive {
            let want = design_flexure_tee(0.3, CompressionFlange { width: be, thickness: hf }, 0.54, 0.06, p.value.mu, &mat, true, 0.04);
            close(p.value.as_required, want.as_required, 1e-12, "As");
            assert!(st.as_bottom <= sr.as_bottom + 1e-15);
        }
    }
    assert!(d_tee.trace.is_some());
    let t = d_tee.trace.unwrap();
    assert!(t.sections.iter().any(|s| s.heading.starts_with("Flange")));
    // The settings round trip keeps the flange input; the default writes nothing new.
    let s = ConcreteDesignSettings { defaults: tee, ..Default::default() };
    let json = serde_json::to_string(&s).unwrap();
    assert!(json.contains("FromSlab"));
    let back: ConcreteDesignSettings = serde_json::from_str(&json).unwrap();
    assert_eq!(back, s);
    let plain = serde_json::to_string(&ConcreteDesignSettings::default()).unwrap();
    for key in ["flange", "statically_determinate", "sway_magnification", "beta_ds", "second_order"] {
        assert!(!plain.contains(key), "{key} written by default");
    }
}
