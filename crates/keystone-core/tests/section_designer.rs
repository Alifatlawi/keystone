//! Section Designer properties against hand calculations and published
//! values. Units: metres (dimensions given in mm and converted).
//!
//! * Shapes built from polygons give the parametric shapes' A, I, S and Z
//!   exactly (rectangle, I, channel, tee, angle).
//! * J of rectangles against the exact Saint-Venant series (Timoshenko &
//!   Goodier, *Theory of Elasticity*, §109: J = k1·a·b³ with
//!   k1 = 1/3·[1 − (192/π⁵)(b/a)·Σ tanh(nπa/2b)/n⁵], n odd; the tabulated
//!   k1 = 0.141, 0.196, 0.229, 0.263, 0.281, 0.291, 0.312 for a/b = 1, 1.5,
//!   2, 3, 4, 5, 10, as in Roark's Table 10.1) within 0.1 %, converging with
//!   refinement; a hollow square against Bredt; open thin-walled shapes
//!   against the thin-walled formulas.
//! * Angle principal axes (tan 2α = 2·I23/(I33 − I22)) and the AISC tan α.
//! * The plastic modulus of a tee by hand; a composite section with a
//!   modular ratio by hand; shear centre and warping constant of a channel
//!   and an I against the thin-walled formulas; shear areas 5/6 (rectangle)
//!   and 6/7 (circle) for ν = 0 (Cowper 1966).

use keystone_core::properties::designer::{DesignPart, DesignedSection, MaterialRatios, Placement};
use keystone_core::{MaterialId, SectionShape};
use std::f64::consts::PI;

const MM: f64 = 1e-3;

fn one(_: Option<MaterialId>) -> MaterialRatios {
    MaterialRatios::ONE
}

fn computed(parts: Vec<DesignPart>) -> DesignedSection {
    let mut d = DesignedSection { parts, ..Default::default() };
    d.compute(&one, MaterialRatios::ONE, true).expect("computes");
    d
}

fn rel(a: f64, b: f64) -> f64 {
    ((a - b) / b).abs()
}

fn poly(points: &[[f64; 2]]) -> DesignPart {
    DesignPart::polygon(points.iter().map(|p| [p[0] * MM, p[1] * MM]).collect())
}

/// Exact Saint-Venant torsion constant of an a × b rectangle (a ≥ b).
fn rect_j(a: f64, b: f64) -> f64 {
    let (a, b) = if a >= b { (a, b) } else { (b, a) };
    let mut s = 0.0;
    let mut n = 1.0;
    while n < 200.0 {
        s += (n * PI * a / (2.0 * b)).tanh() / n.powi(5);
        n += 2.0;
    }
    a * b.powi(3) / 3.0 * (1.0 - 192.0 / PI.powi(5) * (b / a) * s)
}

#[test]
fn rectangles_match_the_exact_torsion_series_and_tables() {
    // (a/b, tabulated k1): Timoshenko & Goodier Table 6 / Roark Table 10.1.
    for (ratio, k1) in [(1.0, 0.141), (1.5, 0.196), (2.0, 0.229), (3.0, 0.263), (4.0, 0.281), (5.0, 0.291), (10.0, 0.312)] {
        let (a, b) = (100.0 * ratio, 100.0);
        let d = computed(vec![poly(&[[0.0, 0.0], [a, 0.0], [a, b], [0.0, b]])]);
        let p = &d.computed;
        let exact = rect_j(a * MM, b * MM);
        let table = k1 * a * MM * (b * MM).powi(3);
        println!("a/b = {ratio}: J/exact = {:.6}, J/table = {:.4}, fe = {:?}", p.torsion / exact, p.torsion / table, p.fe);
        assert!(rel(p.torsion, exact) < 1e-3, "a/b = {ratio}: {} vs {exact}", p.torsion);
        assert!(rel(p.torsion, table) < 3e-3);
        // Exact integrals.
        assert!(rel(p.area, a * b * MM * MM) < 1e-13);
        assert!(rel(p.i33, b * a.powi(3) / 12.0 * MM.powi(4)) < 1e-12);
        assert!(rel(p.i22, a * b.powi(3) / 12.0 * MM.powi(4)) < 1e-12);
        assert!(rel(p.z33, b * a * a / 4.0 * MM.powi(3)) < 1e-9);
        // Cowper's shear coefficient for ν = 0: 5/6.
        assert!(rel(p.as2, 5.0 / 6.0 * a * b * MM * MM) < 3e-3, "{}", p.as2 / (a * b * MM * MM));
    }
}

#[test]
fn torsion_converges_with_refinement() {
    // A 3:1 rectangle: the error falls as the mesh is refined (the
    // tolerance stops the refinement; here we refine by hand through the
    // element size of the computation).
    let d = computed(vec![poly(&[[0.0, 0.0], [300.0, 0.0], [300.0, 100.0], [0.0, 100.0]])]);
    let exact = rect_j(0.3, 0.1);
    let fe = d.computed.fe.unwrap();
    println!("3:1: error {:.2e}, change in the last refinement {:.2e}, {fe:?}", rel(d.computed.torsion, exact), fe.j_change);
    assert!(fe.j_change < 1e-3);
    assert!(rel(d.computed.torsion, exact) < fe.j_change.max(1e-4));
}

#[test]
fn torsion_convergence_study() {
    // 2:1 rectangle and an I: J on the starting mesh and three refinements.
    let rect = DesignedSection { parts: vec![poly(&[[0.0, 0.0], [200.0, 0.0], [200.0, 100.0], [0.0, 100.0]])], ..Default::default() };
    let exact = rect_j(0.2, 0.1);
    let levels = rect.torsion_convergence(3).unwrap();
    let errors: Vec<f64> = levels.iter().map(|(_, j)| rel(*j, exact)).collect();
    println!("rectangle: {:?} errors {errors:?}", levels.iter().map(|l| l.0).collect::<Vec<_>>());
    for w in errors.windows(2) {
        assert!(w[1] < w[0], "the error falls with refinement: {errors:?}");
    }
    assert!(errors[3] < 1e-5);
    let i = DesignedSection::from_shape(i_section());
    let levels = i.torsion_convergence(3).unwrap();
    let js: Vec<f64> = levels.iter().map(|l| l.1).collect();
    println!("I: {:?} J {js:?}", levels.iter().map(|l| l.0).collect::<Vec<_>>());
    let changes: Vec<f64> = js.windows(2).map(|w| rel(w[1], w[0])).collect();
    for w in changes.windows(2) {
        assert!(w[1] < w[0], "the changes shrink: {changes:?}");
    }
    assert!(changes[2] < 1e-3);
}

fn i_section() -> SectionShape {
    SectionShape::ISection { depth: 0.3, flange_width: 0.15, flange_thickness: 0.0107, web_thickness: 0.0071, root_radius: 0.0 }
}

fn i_polygon(d: f64, b: f64, tf: f64, tw: f64) -> DesignPart {
    let (z0, z1) = ((b - tw) / 2.0, (b + tw) / 2.0);
    poly(&[[0.0, 0.0], [tf, 0.0], [tf, z0], [d - tf, z0], [d - tf, 0.0], [d, 0.0], [d, b], [d - tf, b], [d - tf, z1], [tf, z1], [tf, b], [0.0, b]])
}

/// A, I, S, Z of a designed section equal the parametric shape's.
fn same_as_parametric(d: &DesignedSection, shape: &SectionShape, tol: f64) {
    let (p, q) = (&d.computed, shape.properties());
    for (name, a, b) in [
        ("A", p.area, q.area),
        ("I33", p.i33, q.i33),
        ("I22", p.i22, q.i22),
        ("S33", p.s33, q.s33),
        ("S22", p.s22, q.s22),
        ("Z33", p.z33, q.z33),
        ("Z22", p.z22, q.z22),
    ] {
        assert!(rel(a, b) < tol, "{}: {name} {a} vs {b}", shape.kind_label());
    }
}

#[test]
fn i_section_from_a_polygon_matches_the_parametric_shape() {
    let (d, b, tf, tw) = (300.0, 150.0, 10.7, 7.1);
    let shape = i_section();
    let s = computed(vec![i_polygon(d, b, tf, tw)]);
    same_as_parametric(&s, &shape, 1e-9);
    // The same shape placed as a part.
    let placed = computed(vec![DesignPart::shape(shape.clone(), Placement { offset: [0.5, -0.2], ..Default::default() })]);
    same_as_parametric(&placed, &shape, 1e-9);
    let p = &s.computed;
    assert_eq!(p.i23, 0.0);
    assert!(p.shear_centre[0].abs() < 1e-6 && p.shear_centre[1].abs() < 1e-6, "{:?}", p.shear_centre);
    // J: thin-walled plates (2·b·tf³ + (d − tf)·tw³)/3, and with the
    // junction and end corrections of El Darwish & Johnston (r = 0).
    let plates = (2.0 * b * tf.powi(3) + (d - tf) * tw.powi(3)) / 3.0 * MM.powi(4);
    let alpha = -0.042 + 0.2204 * tw / tf - 0.0725 * (tw / tf).powi(2);
    let dd = (tf * tf + tw * tw / 4.0) / tf;
    let j1 = b * tf.powi(3) * (1.0 / 3.0 - 0.21 * tf / b * (1.0 - tf.powi(4) / (12.0 * b.powi(4))));
    let edj = (2.0 * j1 + (d - 2.0 * tf) * tw.powi(3) / 3.0 + 2.0 * alpha * dd.powi(4)) * MM.powi(4);
    // Warping constant, thin-walled: tf·b³·h0²/24.
    let cw = tf * b.powi(3) * (d - tf).powi(2) / 24.0 * MM.powi(6);
    println!(
        "I: J {:.4e} plates {:.4e} ({:+.2}%) EDJ {:.4e} ({:+.2}%); Cw {:.4e} thin {:.4e} ({:+.2}%); As2/(d·tw) {:.3}, As3/(2·b·tf) {:.3}; {:?}",
        p.torsion,
        plates,
        100.0 * (p.torsion / plates - 1.0),
        edj,
        100.0 * (p.torsion / edj - 1.0),
        p.warping,
        cw,
        100.0 * (p.warping / cw - 1.0),
        p.as2 / (d * tw * MM * MM),
        p.as3 / (2.0 * b * tf * MM * MM),
        p.fe
    );
    assert!(rel(p.torsion, edj) < 0.02);
    assert!(rel(p.warping, cw) < 0.02);
}

#[test]
fn channel_shear_centre_and_warping_against_thin_walled_theory() {
    let (d, b, tf, tw) = (200.0, 75.0, 11.5, 8.5);
    let shape = SectionShape::Channel { depth: d * MM, flange_width: b * MM, flange_thickness: tf * MM, web_thickness: tw * MM, root_radius: 0.0 };
    let s = computed(vec![poly(&[[0.0, 0.0], [d, 0.0], [d, b], [d - tf, b], [d - tf, tw], [tf, tw], [tf, b], [0.0, b]])]);
    same_as_parametric(&s, &shape, 1e-9);
    let p = &s.computed;
    let thin = shape.shear_centre();
    let (bp, hp) = (b - tw / 2.0, d - tf);
    let cw = tf * bp.powi(3) * hp * hp / 12.0 * (3.0 * bp * tf + 2.0 * hp * tw) / (6.0 * bp * tf + hp * tw) * MM.powi(6);
    let j = (2.0 * b * tf.powi(3) + (d - tf) * tw.powi(3)) / 3.0 * MM.powi(4);
    println!(
        "channel: shear centre {:?} thin-walled {:?}; Cw {:.4e} thin {:.4e} ({:+.2}%); J {:.4e} plates {:.4e} ({:+.2}%)",
        p.shear_centre,
        thin,
        p.warping,
        cw,
        100.0 * (p.warping / cw - 1.0),
        p.torsion,
        j,
        100.0 * (p.torsion / j - 1.0)
    );
    assert!(p.shear_centre[0].abs() < 1e-6);
    assert!(rel(p.shear_centre[1], thin[1]) < 0.03);
    assert!(rel(p.warping, cw) < 0.05);
}

#[test]
fn tee_plastic_modulus_by_hand() {
    // Flange 200 × 20 on a stem 10 × 180 (depth 200): A = 5800 mm²; the
    // plastic neutral axis is 2900/200 = 14.5 mm below the top;
    // Z = 200·14.5²/2 + 200·5.5²/2 + 1800·(5.5 + 90) = 195 950 mm³.
    let s = computed(vec![poly(&[[180.0, 0.0], [200.0, 0.0], [200.0, 200.0], [180.0, 200.0]]), poly(&[[0.0, 95.0], [180.0, 95.0], [180.0, 105.0], [0.0, 105.0]])]);
    let p = &s.computed;
    assert!(rel(p.area, 5800.0 * MM * MM) < 1e-12);
    assert!(rel(p.z33, 195_950.0 * MM.powi(3)) < 1e-9, "{}", p.z33 / MM.powi(3));
    let yc = (4000.0 * 190.0 + 1800.0 * 90.0) / 5800.0;
    assert!((p.centroid[0] - yc * MM).abs() < 1e-12);
    assert!((p.pna[0] - (185.5 - yc) * MM).abs() < 1e-9, "{:?}", p.pna);
    let tee = SectionShape::Tee { depth: 0.2, flange_width: 0.2, flange_thickness: 0.02, web_thickness: 0.01, root_radius: 0.0 };
    same_as_parametric(&s, &tee, 1e-9);
    // The shear centre lies near where the plate centre lines meet (thin-walled).
    let thin = tee.shear_centre();
    println!("tee: shear centre {:?} thin {:?}", p.shear_centre, thin);
    assert!((p.shear_centre[0] - thin[0]).abs() < 0.03 * 0.2);
}

#[test]
fn angle_principal_axes() {
    // L 150 × 90 × 10 without radii, by rectangles: vertical leg y 0..150,
    // z 0..10; horizontal leg y 0..10, z 10..90.
    let (d, b, t) = (150.0, 90.0, 10.0);
    let rects = [(0.0, d, 0.0, t), (0.0, t, t, b)];
    let area: f64 = rects.iter().map(|r| (r.1 - r.0) * (r.3 - r.2)).sum();
    let yc = rects.iter().map(|r| (r.1 - r.0) * (r.3 - r.2) * (r.0 + r.1) / 2.0).sum::<f64>() / area;
    let zc = rects.iter().map(|r| (r.1 - r.0) * (r.3 - r.2) * (r.2 + r.3) / 2.0).sum::<f64>() / area;
    let (mut iy, mut iz, mut iyz) = (0.0, 0.0, 0.0);
    for r in rects {
        let (h, w) = (r.1 - r.0, r.3 - r.2);
        let (dy, dz) = ((r.0 + r.1) / 2.0 - yc, (r.2 + r.3) / 2.0 - zc);
        iy += w * h.powi(3) / 12.0 + h * w * dy * dy;
        iz += h * w.powi(3) / 12.0 + h * w * dz * dz;
        iyz += h * w * dy * dz;
    }
    let s = computed(vec![poly(&[[0.0, 0.0], [d, 0.0], [d, t], [t, t], [t, b], [0.0, b]])]);
    let p = &s.computed;
    let mm4 = MM.powi(4);
    assert!(rel(p.i33, iy * mm4) < 1e-12 && rel(p.i22, iz * mm4) < 1e-12 && rel(p.i23, iyz * mm4) < 1e-12);
    let alpha = 0.5 * (2.0 * iyz / (iy - iz)).atan();
    assert!((p.principal_angle - alpha.to_degrees()).abs() < 1e-9);
    let mean = (iy + iz) / 2.0;
    let r = ((iy - iz).powi(2) / 4.0 + iyz * iyz).sqrt();
    assert!(rel(p.i33_principal, (mean + r) * mm4) < 1e-12, "the major axis is near 2 for the long vertical leg");
    assert!(rel(p.i22_principal, (mean - r) * mm4) < 1e-12);
    println!("L150x90x10: α = {:.3}°, tan α = {:.4}", p.principal_angle, p.principal_angle.to_radians().tan().abs());
    // The AISC tan α of the L6×4×1/2 (AISC Shapes Database v16.0: 0.440),
    // with the root fillet (k = 1 in: r = k − t = 0.5 in; toe radii not modelled).
    let inch = 0.0254;
    let l = SectionShape::Angle { depth: 6.0 * inch, width: 4.0 * inch, flange_thickness: 0.5 * inch, web_thickness: 0.5 * inch, root_radius: 0.5 * inch };
    let s = computed(vec![DesignPart::shape(l, Placement::default())]);
    let tan = s.computed.principal_angle.to_radians().tan().abs();
    println!("L6x4x1/2: tan α = {tan:.4}");
    assert!((tan - 0.440).abs() < 0.005, "{tan}");
}

#[test]
fn rotated_rectangle_principal_axes() {
    let mut part = DesignPart::rectangle([0.0, 0.0], 0.1, 0.05);
    part.rotate(30.0, [0.0, 0.0]);
    let s = computed(vec![part]);
    let p = &s.computed;
    assert!((p.principal_angle + 30.0).abs() < 1e-9, "{}", p.principal_angle);
    assert!(rel(p.i33_principal, 0.05 * 0.1f64.powi(3) / 12.0) < 1e-12);
    assert!(rel(p.i22_principal, 0.1 * 0.05f64.powi(3) / 12.0) < 1e-12);
    // J does not depend on the orientation.
    assert!(rel(p.torsion, rect_j(0.1, 0.05)) < 1e-3);
}

#[test]
fn hollow_box_against_bredt() {
    // 200 × 200 × 10: Bredt J = 4·Am²·t/pm = 190³·10 mm⁴.
    let s = computed(vec![DesignPart {
        geometry: keystone_core::properties::designer::PartGeometry::Polygon {
            points: vec![[0.0, 0.0], [0.2, 0.0], [0.2, 0.2], [0.0, 0.2]],
            holes: vec![vec![[0.01, 0.01], [0.19, 0.01], [0.19, 0.19], [0.01, 0.19]]],
        },
        ..DesignPart::polygon(vec![])
    }]);
    let p = &s.computed;
    let bredt = 190.0f64.powi(3) * 10.0 * MM.powi(4);
    let tube = SectionShape::Tube { depth: 0.2, width: 0.2, flange_thickness: 0.01, web_thickness: 0.01, corner_radius: 0.0 };
    same_as_parametric(&s, &tube, 1e-9);
    println!("box: J {:.4e} Bredt {:.4e} ({:+.2}%), {:?}", p.torsion, bredt, 100.0 * (p.torsion / bredt - 1.0), p.fe);
    // Bredt's mean-line formula leaves out the square corners and the
    // stress variation across the wall: the finite elements are 2.6 %
    // stiffer at t/b = 1/20 and close in on it as the wall gets thinner.
    assert!(p.torsion > bredt && rel(p.torsion, bredt) < 0.03);
    for t in [5.0, 2.5] {
        let o = 200.0;
        let thin = computed(vec![DesignPart {
            geometry: keystone_core::properties::designer::PartGeometry::Polygon {
                points: [[0.0, 0.0], [o, 0.0], [o, o], [0.0, o]].iter().map(|p: &[f64; 2]| [p[0] * MM, p[1] * MM]).collect(),
                holes: vec![[[t, t], [o - t, t], [o - t, o - t], [t, o - t]].iter().map(|p: &[f64; 2]| [p[0] * MM, p[1] * MM]).collect()],
            },
            ..DesignPart::polygon(vec![])
        }]);
        let bredt = (o - t).powi(3) * t * MM.powi(4);
        let e = thin.computed.torsion / bredt - 1.0;
        println!("box t/b = 1/{}: J/Bredt − 1 = {:+.3}% {:?}", o / t, 100.0 * e, thin.computed.fe);
        assert!(e > 0.0 && e < 0.06 * t / 10.0 * 2.0, "{e}");
    }
    // The same box as two parts: a solid square and an opening.
    let s2 = computed(vec![DesignPart::rectangle([0.1, 0.1], 0.2, 0.2), DesignPart { opening: true, ..DesignPart::rectangle([0.1, 0.1], 0.18, 0.18) }]);
    assert!(rel(s2.computed.area, p.area) < 1e-12 && rel(s2.computed.torsion, p.torsion) < 1e-3);
}

#[test]
fn composite_section_with_a_modular_ratio() {
    // Concrete 300 wide × 600 deep on a steel plate 300 × 20 (n = 200/30).
    let n = 200.0 / 30.0;
    let steel = <MaterialId as keystone_core::ids::EntityId>::from_raw(1);
    let mut s = DesignedSection {
        parts: vec![
            poly(&[[20.0, 0.0], [620.0, 0.0], [620.0, 300.0], [20.0, 300.0]]),
            DesignPart { material: Some(steel), ..poly(&[[0.0, 0.0], [20.0, 0.0], [20.0, 300.0], [0.0, 300.0]]) },
        ],
        ..Default::default()
    };
    let ratios = |m: Option<MaterialId>| match m {
        Some(_) => MaterialRatios { e: n, g: n, mass: 7850.0 / 2400.0, weight: 7850.0 / 2400.0 },
        None => MaterialRatios::ONE,
    };
    s.compute(&ratios, MaterialRatios::ONE, true).unwrap();
    let p = &s.computed;
    let (ac, ap) = (180_000.0, n * 6000.0);
    let yc = (ac * 320.0 + ap * 10.0) / (ac + ap);
    let i = 300.0 * 600f64.powi(3) / 12.0 + ac * (320.0 - yc).powi(2) + n * 300.0 * 20f64.powi(3) / 12.0 + ap * (yc - 10.0).powi(2);
    assert!(rel(p.area, (ac + ap) * MM * MM) < 1e-12);
    assert!((p.centroid[0] - yc * MM).abs() < 1e-12, "{} vs {}", p.centroid[0], yc * MM);
    assert!(rel(p.i33, i * MM.powi(4)) < 1e-12);
    assert!(rel(p.mass_area, (ac + 6000.0 * 7850.0 / 2400.0) * MM * MM) < 1e-12);
    assert_eq!(p.ratios, vec![1.0, n]);
}

#[test]
fn circle_shear_area_six_sevenths() {
    let s = computed(vec![DesignPart::shape(SectionShape::Circle { diameter: 0.3 }, Placement::default())]);
    let p = &s.computed;
    println!("circle: As/A = {:.4}, J/(πd⁴/32) = {:.5}", p.as2 / p.area, p.torsion / (PI * 0.3f64.powi(4) / 32.0));
    assert!(rel(p.as2, 6.0 / 7.0 * p.area) < 3e-3);
    // J of the 128-gon against the circle's polar moment.
    assert!(rel(p.torsion, PI * 0.3f64.powi(4) / 32.0) < 2e-3);
}

#[test]
fn built_up_section_two_channels_and_a_plate() {
    // Two channels toes out, webs 100 apart, with a cover plate 300 × 10 on top.
    let c = SectionShape::Channel { depth: 0.2, flange_width: 0.075, flange_thickness: 0.0115, web_thickness: 0.0085, root_radius: 0.0 };
    let props = c.properties();
    // Profiles are centred: the back of the web is at z = lo.
    let back = -c.profile().bounds().0[1];
    let left = DesignPart::shape(c.clone(), Placement { offset: [0.0, -0.05 - back], rotation: 0.0, mirror: true });
    let right = DesignPart::shape(c.clone(), Placement { offset: [0.0, 0.05 + back], rotation: 0.0, mirror: false });
    let plate = DesignPart::rectangle([0.105, 0.0], 0.01, 0.3);
    let s = computed(vec![left, right, plate]);
    let p = &s.computed;
    let a = 2.0 * props.area + 0.003;
    let yc = (0.003 * 0.105) / a;
    let i33 = 2.0 * props.i33 + 2.0 * props.area * yc * yc + 0.3 * 0.01f64.powi(3) / 12.0 + 0.003 * (0.105 - yc).powi(2);
    assert!(rel(p.area, a) < 1e-12);
    assert!(rel(p.i33, i33) < 1e-10);
    assert!(p.i23.abs() <= 1e-12 * p.i33, "symmetric: {}", p.i23);
    assert!(p.shear_centre[1].abs() < 1e-6);
    assert!(s.as_standard_shape().is_none());
}
