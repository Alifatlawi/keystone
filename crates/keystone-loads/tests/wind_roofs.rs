//! Roof pressures of the wind generator against published examples and
//! hand values:
//! * ASCE 7-22: StructSuite "Wind load calculation example, ASCE 7-22
//!   Chapter 27, gable roof house" (V = 100 mph, Exposure C, 48 × 32 ft,
//!   eave 18 ft, ridge 26 ft, 6:12): windward Cp −0.33 / +0.15, leeward
//!   −0.6 (h/L = 0.6875), net pressures with GCpi = ±0.18; and the
//!   distance bands with wind parallel to the ridge (h/L = 0.46);
//! * EN 1991-1-4: SCI/SBE "Multi-Storey Steel Buildings Part 3: Actions",
//!   Appendix A (flat roof with parapets, terrain III, vb = 26 m/s,
//!   h0 = 33.5 m, hp = 1.5 m, 120 × 10 m: qp(35 m) = 1.09 kN/m², cs·cd =
//!   0.773, F/G/H with hp/h = 0.045; net zone pressures of Table A.3);
//! * equilibrium: the roof loads of every object add up to the zone
//!   pressures on its true area, for shells, floor load areas and rafters.

use keystone_core::wind::*;
use keystone_core::*;
use keystone_loads::wind::{self, Direction};

const FT: f64 = 0.3048;
const PSF: f64 = 4.448_221_615_260_5 / (FT * FT);

/// A gable building: plan `lx` (along the ridge, X) × `ly`, eaves at `eave`,
/// ridge at `ridge` (Y = ly/2); the roof slopes split along X at `cuts`
/// into separate areas. Four corner columns fixed at the base.
fn gable(lx: f64, ly: f64, eave: f64, ridge: f64, cuts: &[f64]) -> (Model, Vec<AreaId>) {
    let mut m = Model::new("gable");
    let steel = m.materials.insert(Material::steel("STEEL", 345.0e6, 450.0e6));
    let col = m.sections.insert(FrameSection::new("COL", steel, SectionShape::Pipe { diameter: 0.4, thickness: 0.02 }));
    let shell = m.shell_sections.insert(ShellSection::new("ROOF", steel, ShellKind::Shell, 0.01));
    let mut xs = vec![0.0];
    xs.extend_from_slice(cuts);
    xs.push(lx);
    let joint = |m: &mut Model, p: [f64; 3]| {
        if let Some((id, _)) = m.joints.iter().find(|(_, j)| (0..3).all(|k| (j.position[k] - p[k]).abs() < 1e-9)) {
            return id;
        }
        m.add_joint(p)
    };
    let mut areas = Vec::new();
    for w in xs.windows(2) {
        let (x0, x1) = (w[0], w[1]);
        let a = joint(&mut m, [x0, 0.0, eave]);
        let b = joint(&mut m, [x1, 0.0, eave]);
        let c = joint(&mut m, [x1, 0.5 * ly, ridge]);
        let d = joint(&mut m, [x0, 0.5 * ly, ridge]);
        let e = joint(&mut m, [x1, ly, eave]);
        let f = joint(&mut m, [x0, ly, eave]);
        areas.push(m.add_area(vec![a, b, c, d], shell));
        areas.push(m.add_area(vec![d, c, e, f], shell));
    }
    for p in [[0.0, 0.0], [lx, 0.0], [lx, ly], [0.0, ly]] {
        let top = joint(&mut m, [p[0], p[1], eave]);
        let base = m.add_joint([p[0], p[1], 0.0]);
        m.joints[base].restraint = restraint::FIXED;
        m.add_frame(base, top, col);
    }
    (m, areas)
}

fn roof(areas: &[AreaId]) -> WindRoof {
    WindRoof { name: "R1".into(), areas: areas.to_vec(), ..Default::default() }
}

/// Pressure (Pa, + towards the surface) of the named zone of a pattern.
fn zone_p(out: &wind::WindOutcome, suffix: &str, name: &str) -> f64 {
    let k = out.patterns.iter().position(|p| p.suffix == suffix).unwrap_or_else(|| panic!("no pattern {suffix}"));
    out.roofs[0].zones[k].iter().find(|z| z.name.starts_with(name)).unwrap_or_else(|| panic!("no zone {name} in {suffix}")).p
}

#[test]
fn asce_gable_normal_and_parallel_to_the_ridge() {
    let (m, areas) = gable(48.0 * FT, 32.0 * FT, 18.0 * FT, 26.0 * FT, &[4.0 * FT, 22.0 * FT, 26.0 * FT, 44.0 * FT]);
    let mut def = WindLoads::new(WindCode::Asce7_22(Asce7Wind { v: 100.0 * 0.44704, minimum: false, cases: [true, false, false, false], ..Default::default() }));
    def.levels = keystone_core::seismic::LevelSource::User(vec![18.0 * FT]);
    def.roofs = vec![roof(&areas)];
    let out = wind::compute(&m, &def).unwrap();
    let names: Vec<&str> = out.patterns.iter().map(|p| p.suffix.as_str()).collect();
    assert_eq!(names, ["Xa+i", "Xa-i", "Xb+i", "Xb-i", "-Xa+i", "-Xa-i", "-Xb+i", "-Xb-i", "Ya+i", "Ya-i", "Yb+i", "Yb-i", "-Ya+i", "-Ya-i", "-Yb+i", "-Yb-i"]);
    let t = &out.roofs[0].trace;
    // h = 22 ft; qh with Kh by the Table 26.10-1 expression (0.920) vs the
    // example's interpolated 0.916: 0.4 % apart, within the tolerance below.
    assert!((t.find("h").unwrap() - 22.0 * FT).abs() < 1e-9);
    let qh = t.find("qh").unwrap();
    assert!((qh / PSF - 23.45).abs() < 0.005 * 23.45, "qh = {} psf", qh / PSF);
    let tol = 0.12; // psf
    let psf = |p: f64| p / PSF;
    // Wind towards +Y: the −Y slope is windward.
    let cases = [("Ya+i", "−Y side (windward)", -9.21), ("Ya-i", "−Y side (windward)", -2.03), ("Yb+i", "−Y side (windward)", -1.07), ("Yb-i", "−Y side (windward)", 6.10), ("Ya+i", "+Y side (leeward)", -13.75), ("Ya-i", "+Y side (leeward)", -6.58)];
    for (pat, zone, expect) in cases {
        let p = psf(zone_p(&out, pat, zone));
        assert!((p - expect).abs() < tol, "{pat} {zone}: {p:.2} vs {expect}");
    }
    // Wind towards −Y: the +Y slope is windward.
    assert!((psf(zone_p(&out, "-Ya+i", "+Y side (windward)")) + 9.21).abs() < tol);
    // Parallel to the ridge (h/L = 22/48): bands −0.9 to 2h, −0.5, −0.3; second value −0.18.
    for (pat, zone, expect) in [("Xa+i", "0h to 0.5h", -18.84), ("Xa-i", "1h to 2h", -4.88), ("Xa+i", "beyond 2h", -8.67), ("Xb+i", "1h to 2h", -6.64), ("Xb-i", "0h to 0.5h", 0.54)] {
        let p = psf(zone_p(&out, pat, zone));
        assert!((p - expect).abs() < tol, "{pat} {zone}: {p:.2} vs {expect}");
    }
    // The areas were divided at the band edges from both ends (4, 22, 26, 44 ft): each carries one pressure.
    for (k, pat) in out.patterns.iter().enumerate() {
        let loads = &out.roof_loads[k];
        assert_eq!(loads.areas.iter().filter(|(_, kind)| matches!(kind, AreaLoadKind::Uniform { direction: LoadDirection::GlobalZ, .. })).count(), areas.len(), "{}", pat.suffix);
    }
}

#[test]
fn zones_inside_an_object_and_the_resultant() {
    // One area per slope: the bands of wind parallel to the ridge cross them.
    let (m, areas) = gable(48.0 * FT, 32.0 * FT, 18.0 * FT, 26.0 * FT, &[]);
    let mut def = WindLoads::new(WindCode::Asce7_22(Asce7Wind { minimum: false, cases: [true, false, false, false], ..Default::default() }));
    def.directions = [true, false];
    def.roofs = vec![roof(&areas)];
    let e = wind::compute(&m, &def).unwrap_err();
    assert!(e.contains("divide it there") && e.contains("X = "), "{e}");
    // Area-weighted mean: the vertical resultant equals Σ p·A_plan over the zones.
    def.roof_options.fit = ZoneFit::Average;
    let out = wind::compute(&m, &def).unwrap();
    for (k, z) in out.roofs[0].zones.iter().enumerate() {
        let expect: f64 = z.iter().map(|z| -z.p * (z.u[1] - z.u[0]) * (z.v[1] - z.v[0])).sum();
        let mut fz = 0.0;
        for (a, kind) in &out.roof_loads[k].areas {
            if let AreaLoadKind::Uniform { direction: LoadDirection::GlobalZ, value } = kind {
                let pts = m.area_points(*a);
                let pl = keystone_core::polygon::PolygonPlane::of_polygon(&pts).unwrap();
                let true_area = keystone_core::polygon::signed_area(&pts.iter().map(|p| pl.to2(*p)).collect::<Vec<_>>()).abs();
                fz += value * true_area;
            }
        }
        assert!((fz - expect).abs() < 1e-6 * expect.abs(), "pattern {k}: {fz} vs {expect}");
    }
    // Governing: the largest suction of the zones each object touches.
    def.roof_options.fit = ZoneFit::Governing;
    let gov = wind::compute(&m, &def).unwrap();
    let k = gov.patterns.iter().position(|p| p.suffix == "Xa+i").unwrap();
    let pmin = gov.roofs[0].zones[k].iter().map(|z| z.p).fold(0.0, f64::min);
    for (a, kind) in &gov.roof_loads[k].areas {
        if let AreaLoadKind::Uniform { direction: LoadDirection::GlobalZ, value } = kind {
            let n = keystone_core::polygon::PolygonPlane::of_polygon(&m.area_points(*a)).unwrap().n;
            assert!((value.abs() - pmin.abs() * n[2].abs()).abs() < 1e-9 * pmin.abs(), "{value}");
        }
    }
}

#[test]
fn generated_roof_loads_balance_and_are_single_sign() {
    let (mut m, areas) = gable(48.0 * FT, 32.0 * FT, 18.0 * FT, 26.0 * FT, &[4.0 * FT, 22.0 * FT, 26.0 * FT, 44.0 * FT]);
    let mut def = WindLoads::new(WindCode::Asce7_22(Asce7Wind::default()));
    def.roofs = vec![roof(&areas)];
    let (out, applied) = wind::generate(&mut m, &def).unwrap();
    assert!(applied.roof_loads > 0);
    let results = keystone_solver::analyze(&m).unwrap();
    for (k, pat) in out.patterns.iter().enumerate() {
        let case = applied.cases[k];
        let keystone_solver::CaseResult::Static(s) = &results.cases[&case] else { panic!() };
        // Vertical reaction = minus the vertical roof load (walls are horizontal).
        let fz: f64 = out.roofs[0].zones[k].iter().map(|z| -z.p * (z.u[1] - z.u[0]) * (z.v[1] - z.v[0])).sum();
        assert!((s.base_reaction[2] + fz).abs() < 1e-6 * fz.abs().max(1.0), "{}: {} vs {}", pat.suffix, s.base_reaction[2], -fz);
        assert_eq!(wind::one_sign_case(&m, case), pat.roof.is_some(), "{}", pat.suffix);
    }
    // The combination wizard does not reverse the roof cases.
    let settings = keystone_core::combination_settings::CombinationSettings::default();
    let actions = keystone_loads::combinations::case_actions(&m, &settings);
    for a in actions.iter().filter(|a| applied.cases.contains(&a.case)) {
        assert_eq!(a.both_signs, !wind::one_sign_case(&m, a.case), "{}", m.cases[a.case].name);
    }
    // Removing deletes the roof loads too.
    wind::remove(&mut m);
    assert!(m.area_loads.is_empty());
}

#[test]
fn rafters_and_load_areas_carry_the_zone_pressures() {
    // Rafters across the ridge every 2 m, wind parallel to the ridge (bands along X).
    let (mut m, _areas) = gable(12.0, 8.0, 4.0, 6.0, &[]);
    let all: std::collections::BTreeSet<AreaId> = m.areas.iter().map(|(id, _)| id).collect();
    m.delete_areas(&all);
    let steel = m.materials.find("STEEL").unwrap();
    let raf = m.sections.insert(FrameSection::new("RAF", steel, SectionShape::Pipe { diameter: 0.2, thickness: 0.01 }));
    let mut frames = Vec::new();
    for k in 0..=6 {
        let x = 2.0 * k as f64;
        let a = m.add_joint([x, 0.0, 4.0]);
        let b = m.add_joint([x, 4.0, 6.0]);
        let c = m.add_joint([x, 8.0, 4.0]);
        frames.push(m.add_frame(a, b, raf));
        frames.push(m.add_frame(b, c, raf));
    }
    let mut def = WindLoads::new(WindCode::Asce7_22(Asce7Wind { minimum: false, cases: [true, false, false, false], ..Default::default() }));
    def.directions = [true, false];
    def.levels = keystone_core::seismic::LevelSource::User(vec![4.0]);
    def.roofs = vec![WindRoof { name: "R1".into(), frames: frames.clone(), frame_width: 2.0, ..Default::default() }];
    let out = wind::compute(&m, &def).unwrap();
    for (k, zones) in out.roofs[0].zones.iter().enumerate() {
        if zones.is_empty() {
            continue;
        }
        // Σ over rafters of the vertical line load × length in plan… equals Σ p·A_plan.
        let expect: f64 = zones.iter().map(|z| -z.p * (z.u[1] - z.u[0]) * (z.v[1] - z.v[0])).sum();
        let mut fz = 0.0;
        for (f, kind) in &out.roof_loads[k].frames {
            if let FrameLoadKind::Distributed { direction: LoadDirection::GlobalZ, start, end, value_start, .. } = kind {
                let fr = &m.frames[*f];
                let (pi, pj) = (m.joints[fr.joint_i].position, m.joints[fr.joint_j].position);
                let len = ((pj[0] - pi[0]).powi(2) + (pj[1] - pi[1]).powi(2) + (pj[2] - pi[2]).powi(2)).sqrt();
                fz += value_start * (end - start) * len;
            }
        }
        assert!((fz - expect).abs() < 1e-6 * expect.abs(), "pattern {k}: {fz} vs {expect}");
    }
    // Floor load areas: one per slope, loads normal to the area (local 3).
    let (mut m2, areas) = gable(12.0, 8.0, 4.0, 6.0, &[]);
    let mut las = Vec::new();
    for a in areas {
        let joints = m2.areas[a].joints.clone();
        las.push(m2.add_load_area(joints, keystone_core::Distribution::TwoWay, Vec::new()));
    }
    let all: std::collections::BTreeSet<AreaId> = m2.areas.iter().map(|(id, _)| id).collect();
    m2.delete_areas(&all);
    let mut def2 = def.clone();
    def2.directions = [false, true];
    def2.roofs = vec![WindRoof { name: "R1".into(), load_areas: las.clone(), ..Default::default() }];
    let out2 = wind::compute(&m2, &def2).unwrap();
    let k = out2.patterns.iter().position(|p| p.suffix == "Ya+i").unwrap();
    let windward = zone_p(&out2, "Ya+i", "−Y side");
    let la = out2.roof_loads[k].load_areas.iter().find(|(id, _)| *id == las[0]).unwrap();
    assert!((la.1 + windward).abs() < 1e-9 * windward.abs());
}

#[test]
fn en_flat_roof_with_parapets_sbe_msb03() {
    // 120 m along X, 10 m along Y, roof at 33.5 m, parapet 1.5 m.
    let (lx, ly, h0) = (120.0, 10.0, 33.5);
    let (m, areas) = gable(lx, ly, h0, h0, &[]);
    let p = En1991Wind { vb0: 26.0, terrain: TerrainCategory::III, structural: StructuralFactor::Given(0.773), ..Default::default() };
    let mut def = WindLoads::new(WindCode::En1991_1_4(p));
    def.directions = [false, true];
    def.levels = keystone_core::seismic::LevelSource::User(vec![h0]);
    def.roofs = vec![roof(&areas)];
    def.roof_options.parapet = 1.5;
    def.roof_options.fit = ZoneFit::Average;
    let out = wind::compute(&m, &def).unwrap();
    let t = &out.roofs[0].trace;
    assert!((t.find("ze").unwrap() - 35.0).abs() < 1e-9);
    let qp = t.find("qp(ze)").unwrap();
    assert!((qp / 1e3 - 1.09).abs() < 0.01 * 1.09, "qp = {}", qp / 1e3);
    assert!((t.find("hp/h").unwrap() - 1.5 / 33.5).abs() < 1e-12);
    // Wind on the long side (along Y): e = min(120, 67) = 67 m, F/G 6.7 m deep, H the rest of the 10 m.
    let fgh = keystone_loads::wind::en1991_1_4::roof::flat_fgh(1.5 / 33.5);
    for (zone, k) in [("F", 0), ("G", 1), ("H", 2)] {
        for (pat, cpi) in [("Ya+i", 0.2), ("Ya-i", -0.3)] {
            let pz = zone_p(&out, pat, zone);
            let expect = 0.773 * qp * fgh[k] - qp * cpi;
            assert!((pz - expect).abs() < 1e-6, "{pat} {zone}");
        }
    }
    // With the published (rounded) coefficients −1.4, −0.9, −0.7 these are Table A.3: −1.40/−0.85, −0.98/−0.43, −0.81/−0.26 kN/m².
    let net = |cpe: f64, cpi: f64| 0.773 * 1.09 * cpe - 1.09 * cpi;
    for (cpe, plus, minus) in [(-1.4, -1.40, -0.85), (-0.9, -0.98, -0.43), (-0.7, -0.81, -0.26)] {
        assert!((net(cpe, 0.2) - plus).abs() < 0.005 && (net(cpe, -0.3) - minus).abs() < 0.005);
    }
    let zones = &out.roofs[0].zones[out.patterns.iter().position(|p| p.suffix == "Ya+i").unwrap()];
    let f = zones.iter().find(|z| z.name == "F").unwrap();
    // Roof coordinates: u across the ridge (Y, along this wind), v along it (X).
    assert!(((f.u[1] - f.u[0]) - 6.7).abs() < 1e-9 && ((f.v[1] - f.v[0]) - 16.75).abs() < 1e-9);
    // Zone I is beyond e/2 = 33.5 m: absent on a 10 m deep roof.
    assert!(zones.iter().all(|z| z.name != "I"));
}

#[test]
fn en_duopitch_cases_of_table_7_4a() {
    // 20 m along X (ridge), 10 m across Y, eaves 6 m, ridge at 6 + 5·tan 15°.
    let ridge = 6.0 + 5.0 * 15f64.to_radians().tan();
    let (m, areas) = gable(20.0, 10.0, 6.0, ridge, &[]);
    let mut def = WindLoads::new(WindCode::En1991_1_4(En1991Wind::default()));
    def.directions = [false, true];
    def.levels = keystone_core::seismic::LevelSource::User(vec![6.0]);
    def.roofs = vec![roof(&areas)];
    def.roof_options.internal = false;
    def.roof_options.fit = ZoneFit::Average;
    let out = wind::compute(&m, &def).unwrap();
    let names: Vec<&str> = out.patterns.iter().map(|p| p.suffix.as_str()).collect();
    // Four combinations per wind sign (F/G/H −/+ with I/J −/+), plus the Figure 7.1 torsion patterns.
    assert_eq!(&names[..8], ["Ya", "Yb", "Yc", "Yd", "-Ya", "-Yb", "-Yc", "-Yd"]);
    let qp = out.roofs[0].trace.find("qp(ze)").unwrap();
    let cp = |pat: &str, zone: &str| zone_p(&out, pat, zone) / qp;
    // α = 15°: (a) F −0.9, I −0.4, J −1.0; (d) F +0.2, H +0.2, I 0.0, J 0.0.
    assert!((cp("Ya", "F") + 0.9).abs() < 1e-9 && (cp("Ya", "I") + 0.4).abs() < 1e-9 && (cp("Ya", "J") + 1.0).abs() < 1e-9);
    assert!((cp("Yd", "F") - 0.2).abs() < 1e-9 && (cp("Yd", "H") - 0.2).abs() < 1e-9 && cp("Yd", "J").abs() < 1e-9);
    assert!((cp("Yb", "H") + 0.3).abs() < 1e-9 && cp("Yb", "I").abs() < 1e-9);
    // e = min(20, 2·h) with h = the ridge height: J is e/10 behind the ridge.
    let e = 20f64.min(2.0 * ridge);
    let k = out.patterns.iter().position(|p| p.suffix == "Ya").unwrap();
    let j = out.roofs[0].zones[k].iter().find(|z| z.name == "J").unwrap();
    assert!((j.u[0] - 5.0).abs() < 1e-9 && ((j.u[1] - j.u[0]) - 0.1 * e).abs() < 1e-9);
    // Wind along the ridge (X): Table 7.4b at 15°: F −1.3, G −1.3, H −0.6, I −0.5.
    def.directions = [true, false];
    let out = wind::compute(&m, &def).unwrap();
    let qp = out.roofs[0].trace.find("qp(ze)").unwrap();
    for (zone, c) in [("F", -1.3), ("G", -1.3), ("H", -0.6), ("I", -0.5)] {
        assert!((zone_p(&out, "X", zone) / qp - c).abs() < 1e-9, "{zone}");
    }
    let _ = Direction::X;
}
