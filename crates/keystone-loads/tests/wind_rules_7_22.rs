//! Wind rules added in the second Phase 8 wind pass:
//! * ASCE 7-22 Chapter 28 envelope procedure with roof pressures on the
//!   roof objects (Figures 28.3-1, 28.3-2 and 28.3.2.1, read on ASCE
//!   AMPLIFY): zone placement and net pressures against the published
//!   CED S02-048 / Tekla Tedds example (250 × 200 ft, 4 on 12, V = 115 mph,
//!   exposure C: zone 2 −25.5/−15.0, 3 −19.0/−8.5, 2E −36.7/−26.1, 3E
//!   −25.0/−14.5 psf with ±GCpi), and the storey forces plus roof loads
//!   equal to the storey forces without roof objects (28.3.3 included);
//! * EN 1991-1-4 7.5 friction on rafters, purlins and floor load areas:
//!   Ffr = cfr·qp(ze)·Afr as on shell areas.

use keystone_core::wind::*;
use keystone_core::*;
use keystone_loads::wind::asce7::envelope;
use keystone_loads::wind::generate::storey_loads;
use keystone_loads::wind::{self, Direction, WindOutcome};

const FT: f64 = 0.3048;
const MPH: f64 = 0.44704;
const PSF: f64 = 4.448_221_615_260_5 / (FT * FT);

/// The CED / Tedds warehouse, 250 × 200 ft (ridge along X), eaves 20 ft,
/// 4 on 12; roof areas divided at the zone edges: X at 2a, 125 ft and
/// 250 ft − 2a, Y at 50, 100 (ridge) and 150 ft.
fn warehouse() -> (Model, Vec<AreaId>, f64) {
    let (lx, ly, eave) = (250.0 * FT, 200.0 * FT, 20.0 * FT);
    let theta = (4.0f64 / 12.0).atan().to_degrees();
    let rise = 0.5 * ly * (4.0 / 12.0);
    let h = eave + 0.5 * rise;
    let a = envelope::end_zone(ly, h, theta);
    let mut m = Model::new("warehouse");
    let steel = m.materials.insert(Material::steel("STEEL", 345.0e6, 450.0e6));
    let col = m.sections.insert(FrameSection::new("COL", steel, SectionShape::Pipe { diameter: 0.6, thickness: 0.03 }));
    let shell = m.shell_sections.insert(ShellSection::new("ROOF", steel, ShellKind::Shell, 0.01));
    let xs = [0.0, 2.0 * a, 0.5 * lx, lx - 2.0 * a, lx];
    let ys = [0.0, 50.0 * FT, 100.0 * FT, 150.0 * FT, ly];
    let z = |y: f64| eave + rise * (1.0 - (y - 0.5 * ly).abs() / (0.5 * ly));
    let mut areas = Vec::new();
    for wx in xs.windows(2) {
        for wy in ys.windows(2) {
            let js: Vec<JointId> = [[wx[0], wy[0]], [wx[1], wy[0]], [wx[1], wy[1]], [wx[0], wy[1]]].iter().map(|p| m.joint_at_or_add([p[0], p[1], z(p[1])], 1e-6)).collect();
            areas.push(m.add_area(js, shell));
        }
    }
    for p in [[0.0, 0.0], [lx, 0.0], [lx, ly], [0.0, ly]] {
        let top = m.joint_at_or_add([p[0], p[1], eave], 1e-6);
        let base = m.add_joint([p[0], p[1], 0.0]);
        m.joints[base].restraint = restraint::FIXED;
        m.add_frame(base, top, col);
    }
    (m, areas, theta)
}

fn envelope_def(theta: f64, areas: &[AreaId]) -> WindLoads {
    let env = Asce7Envelope { roof_angle: theta, ridge_along_x: true, torsion: true };
    let mut def = WindLoads::new(WindCode::Asce7_22(Asce7Wind { v: 115.0 * MPH, exposure: Exposure::C, ke: Some(1.0), minimum: true, procedure: Asce7Procedure::Envelope(env), ..Default::default() }));
    def.levels = keystone_core::seismic::LevelSource::User(vec![20.0 * FT]);
    if !areas.is_empty() {
        def.roofs = vec![WindRoof { name: "R".into(), areas: areas.to_vec(), ..Default::default() }];
    }
    def
}

/// The net pressure on an area (positive towards it) from its global load components.
fn pressure_on(m: &Model, out: &WindOutcome, k: usize, area: AreaId) -> f64 {
    let pts = m.area_points(area);
    let (e1, e2) = ([pts[1][0] - pts[0][0], pts[1][1] - pts[0][1], pts[1][2] - pts[0][2]], [pts[3][0] - pts[0][0], pts[3][1] - pts[0][1], pts[3][2] - pts[0][2]]);
    let mut n = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    n = n.map(|c| c / len * len.signum());
    if n[2] < 0.0 {
        n = n.map(|c| -c);
    }
    let mut f = [0.0; 3];
    for (a, kind) in &out.roof_loads[k].areas {
        if *a == area {
            if let AreaLoadKind::Uniform { direction, value } = kind {
                let i = match direction {
                    LoadDirection::GlobalX => 0,
                    LoadDirection::GlobalY => 1,
                    LoadDirection::GlobalZ => 2,
                    _ => panic!("global components only"),
                };
                f[i] += value;
            }
        }
    }
    // f = −p·n.
    -(f[0] * n[0] + f[1] * n[1] + f[2] * n[2])
}

/// Total horizontal roof load of a pattern along `i` (N): value × true area.
fn roof_horizontal(m: &Model, out: &WindOutcome, k: usize, i: usize) -> f64 {
    let dir = [LoadDirection::GlobalX, LoadDirection::GlobalY][i];
    out.roof_loads[k]
        .areas
        .iter()
        .filter_map(|(a, kind)| match kind {
            AreaLoadKind::Uniform { direction, value } if *direction == dir => {
                let p = m.area_points(*a);
                let (u, v) = ([p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]], [p[3][0] - p[1][0], p[3][1] - p[1][1], p[3][2] - p[1][2]]);
                let c = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
                Some(value * 0.5 * (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt())
            }
            _ => None,
        })
        .sum()
}

/// Moment about the vertical axis through `c` of a pattern's horizontal roof loads.
fn roof_mz(m: &Model, out: &WindOutcome, k: usize, c: [f64; 2]) -> f64 {
    out.roof_loads[k]
        .areas
        .iter()
        .filter_map(|(a, kind)| {
            let AreaLoadKind::Uniform { direction, value } = kind else { return None };
            let p = m.area_points(*a);
            let (u, v) = ([p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]], [p[3][0] - p[1][0], p[3][1] - p[1][1], p[3][2] - p[1][2]]);
            let cr = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let f = value * 0.5 * (cr[0] * cr[0] + cr[1] * cr[1] + cr[2] * cr[2]).sqrt();
            let (x, y) = (p.iter().map(|q| q[0]).sum::<f64>() / 4.0 - c[0], p.iter().map(|q| q[1]).sum::<f64>() / 4.0 - c[1]);
            match direction {
                LoadDirection::GlobalX => Some(-y * f),
                LoadDirection::GlobalY => Some(x * f),
                _ => None,
            }
        })
        .sum()
}

fn area_at(m: &Model, areas: &[AreaId], x: f64, y: f64) -> AreaId {
    *areas
        .iter()
        .find(|&&a| {
            let p = m.area_points(a);
            let (xl, xh) = (p.iter().map(|q| q[0]).fold(f64::INFINITY, f64::min), p.iter().map(|q| q[0]).fold(f64::NEG_INFINITY, f64::max));
            let (yl, yh) = (p.iter().map(|q| q[1]).fold(f64::INFINITY, f64::min), p.iter().map(|q| q[1]).fold(f64::NEG_INFINITY, f64::max));
            x > xl && x < xh && y > yl && y < yh
        })
        .unwrap()
}

#[test]
fn envelope_roof_pressures_of_the_ced_tedds_example() {
    let (m, areas, theta) = warehouse();
    let out = wind::compute(&m, &envelope_def(theta, &areas)).unwrap();
    let names: Vec<&str> = out.patterns.iter().map(|p| p.suffix.as_str()).collect();
    // Load cases 1/2 and 3/4: 2 directions × 2 senses × 2 corners × ±GCpi each; the minimum on the walls.
    assert_eq!(names.len(), 2 * 2 * 2 * 2 * 2 + 2, "{names:?}");
    assert!(names.contains(&"Ya+i") && names.contains(&"-XTb-i") && names.contains(&"minY"));
    let k = |s: &str| out.patterns.iter().position(|p| p.suffix == s).unwrap();
    let ft = FT;
    // Wind towards +Y (across the ridge, Load Case 1), windward corner "a":
    // the end zones lie at the corner's end; the published nets (psf).
    let check = |pattern: &str, x: f64, y: f64, published: f64| {
        let p = pressure_on(&m, &out, k(pattern), area_at(&m, &areas, x * ft, y * ft)) / PSF;
        assert!((p - published).abs() < 0.15, "{pattern} at ({x}, {y}) ft: {p:.2} vs {published} psf");
    };
    let corner_x = |pattern: &str| -> f64 {
        // The 2E zone of the windward slope sits at one end; find which.
        let lo = pressure_on(&m, &out, k(pattern), area_at(&m, &areas, 5.0 * ft, 25.0 * ft));
        if lo / PSF < -30.0 { 5.0 } else { 245.0 }
    };
    for (pat, sgn) in [("Ya+i", 0), ("Ya-i", 1)] {
        let xe = corner_x(pat);
        let xi = if xe < 100.0 { 200.0 } else { 50.0 };
        check(pat, xi, 25.0, [-25.5, -15.0][sgn]); // zone 2 within min(0.5·200, 2.5·20) = 50 ft
        check(pat, xi, 75.0, [-19.0, -8.5][sgn]); // zone 3 on the windward slope beyond 50 ft
        check(pat, xi, 175.0, [-19.0, -8.5][sgn]); // zone 3, leeward slope
        check(pat, xe, 25.0, [-36.7, -26.1][sgn]); // zone 2E
        check(pat, xe, 75.0, [-25.0, -14.5][sgn]); // zone 3E beyond 50 ft
        check(pat, xe, 175.0, [-25.0, -14.5][sgn]); // zone 3E leeward
    }
    // The corners a and b put the end zones at opposite ends.
    assert_ne!(corner_x("Ya+i"), corner_x("Yb+i"));
    // Wind towards −Y: zone 2 from the far eave (y = 200 ft) over 50 ft.
    let p = pressure_on(&m, &out, k("-Ya+i"), area_at(&m, &areas, 125.0 * ft - 1.0, 175.0 * ft)) / PSF;
    assert!((p + 25.5).abs() < 0.15 || (p + 36.7).abs() < 0.15, "{p}");
    // Load Case 2 (wind along X, the ridge): zone 2 on the slope at the corner's side, 3 on the other, 2E/3E at the windward gable end.
    let q = 34.5 * 0.85;
    let net = |gcpf: f64| q * (gcpf - 0.18);
    let x_in = pressure_on(&m, &out, k("Xa+i"), area_at(&m, &areas, 100.0 * ft, 25.0 * ft)) / PSF;
    let x_other = pressure_on(&m, &out, k("Xa+i"), area_at(&m, &areas, 100.0 * ft, 175.0 * ft)) / PSF;
    let mut pair = [x_in, x_other];
    pair.sort_by(f64::total_cmp);
    assert!((pair[0] - net(-0.69)).abs() < 0.15 && (pair[1] - net(-0.37)).abs() < 0.15, "{pair:?}");
    let e = pressure_on(&m, &out, k("Xa+i"), area_at(&m, &areas, 5.0 * ft, 25.0 * ft)) / PSF;
    let e2 = pressure_on(&m, &out, k("Xa+i"), area_at(&m, &areas, 5.0 * ft, 175.0 * ft)) / PSF;
    let mut pe = [e, e2];
    pe.sort_by(f64::total_cmp);
    assert!((pe[0] - net(-1.07)).abs() < 0.15 && (pe[1] - net(-0.53)).abs() < 0.15, "{pe:?}");
    // Load Case 3: the half away from the windward corner gets 2T/3T.
    let t = envelope::lc3(theta);
    let xe = corner_x("YTa+i");
    let far = if xe < 100.0 { 200.0 } else { 50.0 };
    let pt = pressure_on(&m, &out, k("YTa+i"), area_at(&m, &areas, far * ft, 25.0 * ft)) / PSF;
    assert!((pt - net(t[1])).abs() < 0.15, "2T: {pt} vs {}", net(t[1]));
    assert!(out.roofs[0].trace.steps.iter().any(|s| matches!(s, wind::TraceStep::Note(n) if n.contains("Load Case 2") && n.contains("not stated"))));
}

/// With roof objects the storey forces leave out the roof's horizontal
/// part; storey forces plus roof loads equal the storey forces of the same
/// definition without roof objects, in every pattern (here 28.3.3 governs
/// across the ridge: the roof's horizontal part is against the wind).
#[test]
fn envelope_totals_with_and_without_roof_objects() {
    let (m, areas, theta) = warehouse();
    let with = wind::compute(&m, &envelope_def(theta, &areas)).unwrap();
    let without = wind::compute(&m, &envelope_def(theta, &[])).unwrap();
    assert!(without.directions[1].trace.steps.iter().any(|s| matches!(s, wind::TraceStep::Note(n) if n.contains("28.3.3"))));
    for (k, p) in with.patterns.iter().enumerate() {
        let base = p.suffix.trim_end_matches("+i").trim_end_matches("-i");
        let q = without.patterns.iter().find(|q| q.suffix == base).unwrap_or_else(|| panic!("{base}"));
        let a = storey_loads(&with, p);
        let b = storey_loads(&without, q);
        let along = p.forces[0].0.index();
        let tol = 1e-6 * b[0].force[0].abs().max(b[0].force[1].abs()).max(1.0);
        let total = a[0].force[along] + roof_horizontal(&m, &with, k, along);
        assert!((total - b[0].force[along]).abs() < tol, "{} along the wind: {total} vs {}", p.suffix, b[0].force[along]);
        let across = 1 - along;
        let cross = roof_horizontal(&m, &with, k, across);
        if p.roof.is_none() {
            // The minimum load (28.3.6) stays on the walls.
            assert!(with.roof_loads[k].is_empty(), "{}", p.suffix);
        } else if along == 1 {
            // Load Cases 1/3 (across the ridge): nothing across the wind.
            assert!(cross.abs() < tol, "{}: {cross}", p.suffix);
            // The torsional moment too: the roof loads' moment about the
            // plan centre plus the storey's equals the storey moment
            // without roof objects (the end zones lie at the same end).
            let mz = roof_mz(&m, &with, k, [125.0 * FT, 100.0 * FT]);
            let t = a[0].torsion + mz;
            assert!((t - b[0].torsion).abs() < 1e-6 * b[0].torsion.abs().max(1.0), "{} Mz: {t} vs {}", p.suffix, b[0].torsion);
        } else {
            // Load Cases 2/4: zone 2 (2E) on one slope and 3 (3E) on the
            // other push the roof across the wind (the walls do not):
            // qh·Kd·tan θ·(run of a slope)·[2a·(1.07 − 0.53) + (L − 2a)·(0.69 − 0.37)].
            let h = 20.0 * FT + 0.5 * 100.0 * FT / 3.0;
            let a2 = 2.0 * envelope::end_zone(200.0 * FT, h, theta);
            let qkd = with.roofs[0].trace.steps.iter().find_map(|s| match s {
                wind::TraceStep::Value { symbol, value, .. } if symbol == "pi" => Some(value / 0.18),
                _ => None,
            });
            let qkd = qkd.expect("pi in the trace");
            let hand = qkd * (theta.to_radians().tan()) * 100.0 * FT * (a2 * (1.07 - 0.53) + (250.0 * FT - a2) * (0.69 - 0.37));
            assert!((cross.abs() - hand).abs() < 1e-6 * hand, "{}: {cross} vs {hand}", p.suffix);
            assert_eq!(a[0].force[across], 0.0);
        }
    }
}

#[test]
fn envelope_roof_refusals_and_flat_roofs() {
    let (m, areas, theta) = warehouse();
    // The roof angle of the definition must be the roof's.
    let e = wind::compute(&m, &envelope_def(theta + 5.0, &areas)).unwrap_err();
    assert!(e.contains("roof angle θ"), "{e}");
    // So must the ridge direction.
    let mut d = envelope_def(theta, &areas);
    if let WindCode::Asce7_22(p) = &mut d.code {
        p.procedure = Asce7Procedure::Envelope(Asce7Envelope { roof_angle: theta, ridge_along_x: false, torsion: true });
    }
    assert!(wind::compute(&m, &d).unwrap_err().contains("ridge"));
    // A flat roof 60 × 40 ft at 15 ft: Load Case 1 both ways, the zone 2/3
    // boundary at mid-width, zone 2 (−0.69) over min(0.5·L, 2.5·he) = 30 ft
    // along X (L = 60) and 20 ft along Y (L = 40).
    let mut fm = Model::new("flat");
    let steel = fm.materials.insert(Material::steel("STEEL", 345.0e6, 450.0e6));
    let shell = fm.shell_sections.insert(ShellSection::new("ROOF", steel, ShellKind::Shell, 0.01));
    let col = fm.sections.insert(FrameSection::new("COL", steel, SectionShape::Pipe { diameter: 0.4, thickness: 0.02 }));
    let js: Vec<JointId> = [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]].iter().map(|p| fm.joint_at_or_add([p[0] * FT, p[1] * FT, 15.0 * FT], 1e-6)).collect();
    let roof = fm.add_area(js.clone(), shell);
    for &j in &js {
        let p = fm.joints[j].position;
        let b = fm.add_joint([p[0], p[1], 0.0]);
        fm.joints[b].restraint = restraint::FIXED;
        fm.add_frame(b, j, col);
    }
    let mut def = envelope_def(0.0, &[roof]);
    def.levels = keystone_core::seismic::LevelSource::User(vec![15.0 * FT]);
    def.roof_options.fit = ZoneFit::Average;
    def.roof_options.internal = false;
    let out = wind::compute(&fm, &def).unwrap();
    let k = out.patterns.iter().position(|p| p.suffix == "Xa").unwrap();
    let zones = &out.roofs[0].zones[k];
    let z2 = zones.iter().find(|z| z.name.starts_with("2 ")).unwrap();
    let z3 = zones.iter().filter(|z| z.name.starts_with("3 ")).map(|z| z.area()).sum::<f64>();
    let a = envelope::end_zone(40.0 * FT, 15.0 * FT, 0.0);
    assert!((z2.cp + 0.69).abs() < 1e-12);
    // Flat roof: the ridge axis is X, so u = Y, v = X; zone 2 spans 30 ft along X.
    assert!((z2.v[1] - z2.v[0] - 30.0 * FT).abs() < 1e-9, "{:?}", z2.v);
    assert!((z2.area() - 30.0 * FT * (40.0 * FT - 2.0 * a)).abs() < 1e-6);
    assert!((z3 - 30.0 * FT * (40.0 * FT - 2.0 * a)).abs() < 1e-6);
    let k = out.patterns.iter().position(|p| p.suffix == "Ya").unwrap();
    let z2 = out.roofs[0].zones[k].iter().find(|z| z.name.starts_with("2 ")).unwrap();
    assert!((z2.u[1] - z2.u[0] - 20.0 * FT).abs() < 1e-9, "{:?}", z2.u);
}

/// EN 1991-1-4 7.5 friction on a flat roof 120 × 10 m (wind along X, the
/// long way): beyond min(2b, 4h) = 20 m, Ffr = cfr·qp·Afr = cfr·qp·1000 m²,
/// on rafters (across the roof, 20 m apart), purlins (along it) and floor
/// load areas as on shell areas.
#[test]
fn en_friction_on_frames_and_load_areas() {
    let build = || {
        let mut m = Model::new("flat");
        let steel = m.materials.insert(Material::steel("STEEL", 345.0e6, 450.0e6));
        let col = m.sections.insert(FrameSection::new("COL", steel, SectionShape::Pipe { diameter: 0.4, thickness: 0.02 }));
        for p in [[0.0, 0.0], [120.0, 0.0], [120.0, 10.0], [0.0, 10.0]] {
            let top = m.joint_at_or_add([p[0], p[1], 8.0], 1e-9);
            let base = m.add_joint([p[0], p[1], 0.0]);
            m.joints[base].restraint = restraint::FIXED;
            m.add_frame(base, top, col);
        }
        (m, col)
    };
    let def_for = |roof: WindRoof| {
        let mut def = WindLoads::new(WindCode::En1991_1_4(En1991Wind { torsion: false, ..Default::default() }));
        def.roofs = vec![WindRoof { ridge: RidgeAxis::X, ..roof }];
        def.roof_options.friction = Some(0.01);
        def.roof_options.internal = false;
        def.roof_options.fit = ZoneFit::Average;
        def.levels = keystone_core::seismic::LevelSource::User(vec![8.0]);
        def
    };
    let friction_of = |out: &WindOutcome| -> (usize, f64) {
        let k = out.patterns.iter().position(|p| p.roof.is_some_and(|r| r.direction == Direction::X && r.sign > 0.0)).unwrap();
        (k, out.roofs[0].zones[k].iter().find(|z| z.name == "friction").unwrap().friction)
    };
    // Rafters along Y at x = 0, 20, …, 120 with 20 m strips (cut at the roof's ends).
    let (mut m, col) = build();
    let mut rafters = Vec::new();
    for k in 0..7 {
        let x = 20.0 * k as f64;
        let a = m.joint_at_or_add([x, 0.0, 8.0], 1e-9);
        let b = m.joint_at_or_add([x, 10.0, 8.0], 1e-9);
        rafters.push(m.add_frame(a, b, col));
    }
    let out = wind::compute(&m, &def_for(WindRoof { name: "R".into(), frames: rafters, frame_width: 20.0, ..Default::default() })).unwrap();
    let (k, t) = friction_of(&out);
    let along = |out: &WindOutcome, k: usize, length: f64| -> f64 {
        out.roof_loads[k]
            .frames
            .iter()
            .filter_map(|(_, kind)| match kind {
                FrameLoadKind::Distributed { direction: LoadDirection::GlobalX, start, end, value_start, .. } => Some(value_start * (end - start) * length),
                _ => None,
            })
            .sum()
    };
    let fx = along(&out, k, 10.0);
    assert!((fx - t * 1000.0).abs() < 1e-9 * fx, "rafters: {fx} vs {}", t * 1000.0);
    // Purlins along X at y = 0, 5, 10 with 5 m strips.
    let (mut m2, col2) = build();
    let mut purlins = Vec::new();
    for y in [0.0, 5.0, 10.0] {
        let a = m2.joint_at_or_add([0.0, y, 8.0], 1e-9);
        let b = m2.joint_at_or_add([120.0, y, 8.0], 1e-9);
        purlins.push(m2.add_frame(a, b, col2));
    }
    let out = wind::compute(&m2, &def_for(WindRoof { name: "R".into(), frames: purlins, frame_width: 5.0, ..Default::default() })).unwrap();
    let (k, t) = friction_of(&out);
    let fx = along(&out, k, 120.0);
    assert!((fx - t * 1000.0).abs() < 1e-9 * fx, "purlins: {fx} vs {}", t * 1000.0);
    // Floor load areas 20 × 10 m.
    let (mut m3, _) = build();
    let mut las = Vec::new();
    for k in 0..6 {
        let x0 = 20.0 * k as f64;
        let js: Vec<JointId> = [[x0, 0.0], [x0 + 20.0, 0.0], [x0 + 20.0, 10.0], [x0, 10.0]].iter().map(|p| m3.joint_at_or_add([p[0], p[1], 8.0], 1e-9)).collect();
        las.push(m3.add_load_area(js, Distribution::TwoWay, Vec::new()));
    }
    let out = wind::compute(&m3, &def_for(WindRoof { name: "R".into(), load_areas: las, ..Default::default() })).unwrap();
    let (k, t) = friction_of(&out);
    let fx: f64 = out.roof_loads[k].load_areas_global.iter().filter(|l| l.1 == LoadDirection::GlobalX).map(|l| l.2 * 200.0).sum();
    assert!((fx - t * 1000.0).abs() < 1e-9 * fx, "load areas: {fx} vs {}", t * 1000.0);
}
