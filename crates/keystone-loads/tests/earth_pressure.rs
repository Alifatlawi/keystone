//! Earth and water pressure on walls against hand calculations, through the
//! analysis (Σ reactions and base moments):
//!
//! * a 3 m cantilever wall strip, γ = 18 kN/m³, φ′ = 30°, Rankine
//!   Ka = 1/3: base pressure 18 kPa, resultant ½·18·3 = 27 kN/m at h/3 = 1 m,
//!   base moment 27 kN·m/m;
//! * the same with the water table 1 m below the ground and γ′ = 8 kN/m³,
//!   γw = 10 kN/m³: p(3 m) = Ka·(18·1 + 8·2) + 10·2 = 31.33 kPa, soil
//!   resultant ½·6·1 + ½·(6 + 11.33)·2 = 20.33 kN/m, water ½·20·2 = 20 kN/m,
//!   moments 22.56 and 13.33 kN·m/m about the base;
//! * at rest K0 = 1 − sin 30° = 0.5 (EN 1997-1 Eq. 9.1) with a surcharge of
//!   10 kPa in its own pattern (K0·q = 5 kPa) and merged into the soil;
//! * Coulomb Ka for δ = 2φ′/3 (0.2973, published table) normal part
//!   Ka·cos δ on the wall;
//! * a basement box with the soil outside (all pressures point inwards and
//!   cancel) and a tank with the fluid inside, floor included (Σ vertical
//!   reactions = weight of the water γw·h·A).

use keystone_core::earth::*;
use keystone_core::*;
use keystone_loads::earth::{self, EarthOutcome};
use keystone_solver::{AnalysisResults, CaseResult, StaticResult};

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!((a - b).abs() <= tol * b.abs().max(1.0), "{what}: got {a}, expected {b}");
}

fn material(m: &mut Model) -> MaterialId {
    m.materials.insert(Material {
        name: "C".into(),
        kind: MaterialKind::Other,
        e: 30.0e9,
        nu: 0.2,
        alpha: 1e-5,
        unit_weight: 0.0,
        unit_mass: 0.0,
        fy: 0.0,
        fu: 0.0,
        fc: 0.0,
        grade: None,
    })
}

/// A 1 m wide strip of wall in the XZ plane from Z = 0 to 3, three areas
/// high (mesh lines at Z = 1 and 2), fixed at the base. Corners turn
/// anticlockwise seen from −Y, so local 3 is −Y.
fn wall_strip() -> (Model, Vec<JointId>) {
    let mut m = Model::new("strip");
    let mat = material(&mut m);
    let sec = m.shell_sections.insert(ShellSection::new("W", mat, ShellKind::Shell, 0.3));
    let rows: Vec<[JointId; 2]> = (0..=3).map(|k| [m.add_joint([0.0, 0.0, k as f64]), m.add_joint([1.0, 0.0, k as f64])]).collect();
    for k in 0..3 {
        m.add_area(vec![rows[k][0], rows[k][1], rows[k + 1][1], rows[k + 1][0]], sec);
    }
    for &j in &rows[0] {
        m.joints[j].restraint = restraint::FIXED;
    }
    (m, rows[0].to_vec())
}

fn soil_set(m: &Model, soil: Soil, water: Option<f64>) -> EarthPressureLoads {
    let set = WallSet { name: "W1".into(), areas: m.areas.ids().collect(), side: PressureSide::Negative3, soil: Some(soil), water, gamma_w: 10.0e3 };
    EarthPressureLoads { sets: vec![set], ..Default::default() }
}

fn rankine_soil() -> Soil {
    Soil { gamma: 18.0e3, gamma_sub: 8.0e3, phi: 30.0, beta: 0.0, coefficient: EarthCoefficient::Rankine, ground: 3.0, surcharge: 0.0 }
}

fn static_result(r: &AnalysisResults, case: CaseId) -> &StaticResult {
    match &r.cases[&case] {
        CaseResult::Static(s) => s,
        _ => panic!("not static"),
    }
}

/// Σ reaction Fy and Σ reaction Mx at the base joints of `case`.
fn base(m: &Model, base: &[JointId], pattern: &str) -> (f64, f64) {
    let p = m.patterns.find(pattern).unwrap();
    let case = m.cases.iter().find(|(_, c)| matches!(&c.kind, LoadCaseKind::LinearStatic { loads, .. } if loads[0].pattern == p)).unwrap().0;
    let r = keystone_solver::analyze(m).unwrap();
    let s = static_result(&r, case);
    base.iter().map(|j| s.reactions[j]).fold((0.0, 0.0), |(f, mx), v| (f + v[1], mx + v[3]))
}

fn generate(m: &mut Model, def: &EarthPressureLoads) -> EarthOutcome {
    let out = earth::compute(m, def).unwrap();
    earth::apply(m, def, &out);
    out
}

#[test]
fn rankine_wall_strip_resultant_and_base_moment() {
    let (mut m, b) = wall_strip();
    let def = soil_set(&m, rankine_soil(), None);
    let out = generate(&mut m, &def);
    let set = &out.sets[0];
    close(set.k.unwrap(), 1.0 / 3.0, 1e-12, "Ka");
    close(set.total_at(0.0), 18.0e3, 1e-12, "base pressure Ka·γ·h = 18 kPa");
    let r = set.resultant(None);
    close(r.force, 27.0e3, 1e-12, "resultant ½·18·3 = 27 kN/m");
    close(r.height(), 1.0, 1e-12, "at h/3");
    close(r.moment, 27.0e3, 1e-12, "base moment 27 kN·m/m");
    assert_eq!(out.patterns.len(), 1);
    assert_eq!(m.patterns.find("EARTH").map(|p| m.patterns[p].category()), Some(ActionCategory::Permanent));
    // Local 3 is −Y and the soil is on the −3 side (at +Y): the pressure
    // points away from the soil, along +3, so the values are positive.
    assert!(m.area_loads.iter().all(|l| matches!(&l.kind, AreaLoadKind::ZProfile { points, .. } if points.last().unwrap()[1] > 0.0)));
    // The analysis: the wall is pushed along −Y, the reactions oppose it.
    let (fy, mx) = base(&m, &b, "EARTH");
    close(fy, 27.0e3, 1e-9, "Σ reactions = 27 kN");
    close(-mx, 27.0e3, 1e-9, "base moment = 27 kN·m");
}

#[test]
fn water_table_one_metre_below_the_ground() {
    let (mut m, b) = wall_strip();
    let def = soil_set(&m, rankine_soil(), Some(2.0));
    let out = generate(&mut m, &def);
    let set = &out.sets[0];
    close(set.total_at(0.0), 18.0e3 / 3.0 + 16.0e3 / 3.0 + 20.0e3, 1e-12, "p(3) = Ka(18·1 + 8·2) + 10·2 = 31.33 kPa");
    close(set.total_at(2.0), 6.0e3, 1e-12, "Ka·γ·1 at the water table");
    let e = set.resultant(Some(PressureKind::Earth));
    let w = set.resultant(Some(PressureKind::Groundwater));
    close(e.force, 3.0e3 + 0.5 * (6.0e3 + 34.0e3 / 3.0) * 2.0, 1e-12, "soil 20.33 kN/m");
    close(w.force, 20.0e3, 1e-12, "water ½·10·2² = 20 kN/m");
    let e_moment = 3.0e3 * (2.0 + 1.0 / 3.0) + 6.0e3 * 2.0 * 1.0 + 0.5 * (34.0e3 / 3.0 - 6.0e3) * 2.0 * (2.0 / 3.0);
    close(e.moment, e_moment, 1e-12, "soil moment 22.56 kN·m/m");
    close(w.moment, 20.0e3 * 2.0 / 3.0, 1e-12, "water moment 13.33 kN·m/m");
    close(set.resultant(None).force, 40.333_333_333e3, 1e-9, "total 40.33 kN/m");
    // Two patterns: soil and groundwater (a hydrostatic load from Z = 2).
    assert_eq!(out.patterns.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["EARTH", "WATER"]);
    assert!(out.patterns[1].loads.iter().all(|(_, k)| matches!(k, AreaLoadKind::Hydrostatic { level, unit_weight, .. } if *level == 2.0 && *unit_weight == 10.0e3)));
    // Mesh lines at the water table: the analysis matches the hand values.
    let (fy, mx) = base(&m, &b, "EARTH");
    close(fy, e.force, 1e-9, "Σ reactions, soil");
    close(-mx, e_moment, 1e-9, "base moment, soil");
    let (fy, mx) = base(&m, &b, "WATER");
    close(fy, 20.0e3, 1e-9, "Σ reactions, water");
    close(-mx, 20.0e3 * 2.0 / 3.0, 1e-9, "base moment, water");
}

#[test]
fn at_rest_with_surcharge_apart_or_merged() {
    let (mut m, b) = wall_strip();
    let soil = Soil { coefficient: EarthCoefficient::AtRest { ocr: 1.0 }, surcharge: 10.0e3, ..rankine_soil() };
    let def = soil_set(&m, soil, None);
    let out = generate(&mut m, &def);
    close(out.sets[0].k.unwrap(), 0.5, 1e-12, "K0 = 1 − sin 30°");
    assert_eq!(out.patterns.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["EARTH", "EARTH-Q"]);
    assert_eq!(m.patterns.find("EARTH-Q").map(|p| (m.patterns[p].kind, m.patterns[p].category())), Some((PatternType::Live, ActionCategory::Live)));
    let (fy, mx) = base(&m, &b, "EARTH-Q");
    close(fy, 5.0e3 * 3.0, 1e-9, "K0·q·h = 15 kN/m");
    close(-mx, 15.0e3 * 1.5, 1e-9, "at h/2");
    let (fy, _) = base(&m, &b, "EARTH");
    close(fy, 0.5 * 0.5 * 18.0e3 * 9.0, 1e-9, "½·K0·γ·h² = 40.5 kN/m");
    // Merged: one pattern with both, same ids for the soil pattern and case.
    let earth_id = m.patterns.find("EARTH").unwrap();
    let def2 = EarthPressureLoads { surcharge_apart: false, ..def.clone() };
    let out2 = generate(&mut m, &def2);
    assert_eq!(out2.patterns.len(), 1);
    assert_eq!(m.patterns.find("EARTH"), Some(earth_id));
    assert!(m.patterns.find("EARTH-Q").is_none(), "the surcharge pattern is removed");
    assert_eq!(m.cases.len(), 1);
    let (fy, _) = base(&m, &b, "EARTH");
    close(fy, 40.5e3 + 15.0e3, 1e-9, "soil + surcharge");
    // Ground below the top of the wall: no pressure above the ground, the
    // surcharge steps in at the ground level (mesh line at Z = 2).
    let soil = Soil { coefficient: EarthCoefficient::AtRest { ocr: 1.0 }, surcharge: 10.0e3, ground: 2.0, ..rankine_soil() };
    let def3 = EarthPressureLoads { surcharge_apart: false, ..soil_set(&m, soil, None) };
    let out3 = generate(&mut m, &def3);
    close(out3.sets[0].total_at(2.5), 0.0, 0.0, "above the ground");
    close(out3.sets[0].total_at(1.0), 5.0e3 + 9.0e3, 1e-12, "K0·(q + γ·1)");
    let (fy, _) = base(&m, &b, "EARTH");
    close(fy, 5.0e3 * 2.0 + 0.5 * 0.5 * 18.0e3 * 4.0, 1e-9, "K0·q·2 + ½·K0·γ·2²");
}

#[test]
fn coulomb_normal_component() {
    let (mut m, b) = wall_strip();
    let soil = Soil { coefficient: EarthCoefficient::Coulomb { delta: 20.0 }, ..rankine_soil() };
    let def = soil_set(&m, soil, None);
    let out = generate(&mut m, &def);
    let kn = out.sets[0].k.unwrap();
    close(kn, 0.2973 * 20f64.to_radians().cos(), 2e-4, "Ka·cos δ with the published Ka = 0.2973");
    let lines = keystone_loads::trace::render_lines(&[out.sets[0].trace.clone()], &keystone_loads::trace::fmt_si);
    assert!(lines.iter().any(|l| l.contains("Ka = ") && l.contains("0.2973")), "{lines:#?}");
    let (fy, _) = base(&m, &b, "EARTH");
    close(fy, 0.5 * kn * 18.0e3 * 9.0, 1e-9, "½·Ka,n·γ·h²");
}

/// A 4 m × 6 m basement, 3 m deep, walls only (soil outside, ground at the
/// top): every wall is pushed inwards, so Σ horizontal reactions = 0, and
/// the wall at Y = 0 carries ½·K0·γ·h²·4 m towards +Y. A tank with the
/// same walls and a floor, fluid inside to 2.5 m: Σ vertical reactions =
/// γw·2.5·24 m², horizontal ones cancel.
#[test]
fn basement_outside_and_tank_inside() {
    let mut m = Model::new("box");
    let mat = material(&mut m);
    let sec = m.shell_sections.insert(ShellSection::new("W", mat, ShellKind::Shell, 0.3));
    let corners = [[0.0, 0.0], [4.0, 0.0], [4.0, 6.0], [0.0, 6.0]];
    let lo: Vec<JointId> = corners.iter().map(|c| m.add_joint([c[0], c[1], 0.0])).collect();
    let hi: Vec<JointId> = corners.iter().map(|c| m.add_joint([c[0], c[1], 3.0])).collect();
    let mut walls = Vec::new();
    for k in 0..4 {
        // Alternate the joint order so the walls' local 3 do not all point out.
        let (a, b) = (k, (k + 1) % 4);
        let joints = if k % 2 == 0 { vec![lo[a], lo[b], hi[b], hi[a]] } else { vec![lo[a], hi[a], hi[b], lo[b]] };
        walls.push(m.add_area(joints, sec));
    }
    for &j in &lo {
        m.joints[j].restraint = restraint::FIXED;
    }
    let soil = Soil { coefficient: EarthCoefficient::AtRest { ocr: 1.0 }, ..rankine_soil() };
    let set = WallSet { name: "B".into(), areas: walls.clone(), side: PressureSide::Outside, soil: Some(soil), water: None, gamma_w: 10.0e3 };
    let def = EarthPressureLoads { sets: vec![set], ..Default::default() };
    let out = generate(&mut m, &def);
    // Each wall's load points inwards: the wall at Y = 0 (normal ±Y) along +Y.
    for w in &out.sets[0].walls {
        let pts: Vec<[f64; 3]> = m.areas[w.area].joints.iter().map(|&j| m.joints[j].position).collect();
        let n = newell(&pts);
        let c = pts.iter().fold([0.0; 3], |c, p| [c[0] + p[0] / 4.0, c[1] + p[1] / 4.0, 0.0]);
        let inward = [2.0 - c[0], 3.0 - c[1]];
        assert!(w.sign * (n[0] * inward[0] + n[1] * inward[1]) > 0.0, "the load on {:?} points inwards", w.area);
    }
    let r = keystone_solver::analyze(&m).unwrap();
    let case = m.cases.ids().next().unwrap();
    let s = static_result(&r, case);
    let sum = |k: usize| lo.iter().map(|j| s.reactions[j][k]).sum::<f64>();
    close(sum(0), 0.0, 1e-6, "Σ Fx");
    close(sum(1), 0.0, 1e-6, "Σ Fy");

    // The tank: the same walls and a floor, fluid inside up to 2.5 m.
    let floor = m.add_area(vec![lo[0], lo[3], lo[2], lo[1]], sec);
    let mut areas = walls.clone();
    areas.push(floor);
    let set = WallSet { name: "T".into(), areas, side: PressureSide::Inside, soil: None, water: Some(2.5), gamma_w: 10.0e3 };
    let def = EarthPressureLoads { sets: vec![set], ..Default::default() };
    let out = generate(&mut m, &def);
    assert_eq!(out.patterns.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["FLUID"]);
    assert!(m.patterns.find("EARTH").is_none(), "the earth pattern of the old definition is removed");
    let r = keystone_solver::analyze(&m).unwrap();
    let case = m.cases.ids().find(|&c| m.cases[c].name == "FLUID").unwrap();
    let s = static_result(&r, case);
    let sum = |k: usize| lo.iter().map(|j| s.reactions[j][k]).sum::<f64>();
    close(sum(2), 10.0e3 * 2.5 * 24.0, 1e-9, "Σ Fz = weight of the water");
    close(sum(0), 0.0, 1e-6, "Σ Fx");
    close(sum(1), 0.0, 1e-6, "Σ Fy");
    close(out.sets[0].resultant(None).force, 0.5 * 10.0e3 * 2.5 * 2.5, 1e-12, "½·γw·h² per metre");
}

fn newell(points: &[[f64; 3]]) -> [f64; 3] {
    let mut n = [0.0; 3];
    for (k, a) in points.iter().enumerate() {
        let b = points[(k + 1) % points.len()];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

#[test]
fn problems_are_reported() {
    let (m, _) = wall_strip();
    // A single wall with the soil "outside": the side cannot be told.
    let mut def = soil_set(&m, rankine_soil(), None);
    def.sets[0].side = PressureSide::Outside;
    let e = earth::compute(&m, &def).unwrap_err();
    assert!(e.contains("choose the +3 or −3 side"), "{e}");
    def.sets[0].areas.clear();
    assert!(earth::compute(&m, &def).unwrap_err().contains("has no walls"));
    let mut def = soil_set(&m, Soil { coefficient: EarthCoefficient::Rankine, beta: 10.0, ..rankine_soil() }, None);
    assert!(earth::compute(&m, &def).unwrap_err().contains("Coulomb"));
    def.sets[0].soil = None;
    assert!(earth::compute(&m, &def).unwrap_err().contains("neither soil nor a fluid level"));
    // Ground below the walls: nothing to load.
    let def = soil_set(&m, Soil { ground: -1.0, ..rankine_soil() }, None);
    let out = earth::compute(&m, &def).unwrap();
    assert!(out.patterns.is_empty() && out.notes.iter().any(|n| n.contains("Nothing to load")));
}
