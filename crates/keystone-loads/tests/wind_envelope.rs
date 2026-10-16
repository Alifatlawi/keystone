//! ASCE 7-22 envelope procedure (Chapter 28) for low-rise buildings:
//! zone pressures against a published calculation, storey forces and
//! moments against hand values, the low-rise limits, and base reactions of
//! every generated case equal to the applied forces and torsion.

use keystone_core::wind::*;
use keystone_core::*;
use keystone_loads::wind::{self, ForceSet, asce7::envelope, generate::storey_loads};
use keystone_solver::CaseResult;

const FT: f64 = 0.3048;
const MPH: f64 = 0.44704;
const PSF: f64 = 4.448_221_615_260_5 / (FT * FT);

fn envelope_def(env: Asce7Envelope, v: f64) -> WindLoads {
    WindLoads::new(WindCode::Asce7_22(Asce7Wind { v, exposure: Exposure::C, ke: Some(1.0), minimum: true, procedure: Asce7Procedure::Envelope(env), ..Default::default() }))
}

/// CED Engineering course S02-048, example 2 (a Tekla Tedds run "in
/// accordance with ASCE 7-22, envelope method"; the building of the ASCE
/// wind guide's warehouse example): 250 × 200 ft, eave 20 ft, 4 on 12
/// (θ = 18.4°), h = 36.63 ft, a = 14.65 ft, V = 115 mph, exposure C, Kz =
/// 1.02, qh = 34.5 psf, Kd = 0.85, GCpi = ±0.18. Published zone pressures
/// (psf, +GCpi / −GCpi): Load Case 1: 1: 0.52 → 9.9/20.4; 2: −0.69 →
/// −25.5/−15.0; 3: −0.47 → −19.0/−8.5; 4: −0.42 → −17.5/−6.9; 1E: 0.78 →
/// 17.6/28.2; 2E: −1.07 → −36.7/−26.1; 3E: −0.67 → −25.0/−14.5; 4E: −0.62 →
/// −23.4/−12.8; Load Case 2: 5: 0.40 → 6.5/17.0; 5E: 0.61 → 12.6/23.2; 6E:
/// −0.43 → −17.9/−7.3; torsional 1T 0.13 → −1.5/9.1.
#[test]
fn ced_tedds_zone_pressures_and_storey_force() {
    let mut m = templates::space_frame(1, 250.0 * FT, 1, 200.0 * FT, 1, 20.0 * FT);
    let theta = (4.0f64 / 12.0).atan().to_degrees();
    let env = Asce7Envelope { roof_angle: theta, ridge_along_x: true, torsion: true };
    let def = envelope_def(env, 115.0 * MPH);
    let (out, applied) = wind::generate(&mut m, &def).unwrap();
    let lines = out.trace_lines();
    let find = |sym: &str| -> f64 {
        let l = lines.iter().find(|l| l.contains(&format!(": {sym} = "))).unwrap_or_else(|| panic!("{sym}: {lines:#?}"));
        let v = l.rsplit(" = ").next().unwrap().split_whitespace().next().unwrap();
        v.parse().unwrap()
    };
    // 4 on 12 exactly: rise 33.33 ft, h = 36.67 ft (published 36.63 with θ rounded to 18.4°).
    assert!((find("h") / FT - 36.63).abs() < 0.06, "h {}", find("h"));
    assert!((find("a") / FT - 14.65).abs() < 0.03, "a {}", find("a") / FT);
    let qh = find("qh") * 1e3 / PSF;
    // Kz by the expression at 36.63 ft is 1.020.
    assert!((qh - 34.5).abs() < 0.1, "qh {qh}");
    let q = qh * 0.85;
    let c = envelope::lc1(theta);
    let net = |gcpf: f64| [q * (gcpf - 0.18), q * (gcpf + 0.18)];
    let published = [(c[0], [9.9, 20.4]), (c[1], [-25.5, -15.0]), (c[2], [-19.0, -8.5]), (c[3], [-17.5, -6.9]), (c[4], [17.6, 28.2]), (c[5], [-36.7, -26.1]), (c[6], [-25.0, -14.5]), (c[7], [-23.4, -12.8])];
    for (gcpf, p) in published {
        let n = net(gcpf);
        assert!((n[0] - p[0]).abs() < 0.15 && (n[1] - p[1]).abs() < 0.15, "GCpf {gcpf}: {n:?} vs {p:?}");
    }
    for (gcpf, p) in [(envelope::LC2[4], [6.5, 17.0]), (envelope::LC2[10], [12.6, 23.2]), (envelope::LC2[11], [-17.9, -7.3]), (envelope::lc3(theta)[0], [-1.5, 9.1])] {
        let n = net(gcpf);
        assert!((n[0] - p[0]).abs() < 0.15 && (n[1] - p[1]).abs() < 0.15, "GCpf {gcpf}: {n:?} vs {p:?}");
    }
    // Hand value of the storey force for wind along Y (across the ridge,
    // Load Case 1): walls over the tributary height plus the roof.
    let dir = out.directions.iter().find(|d| d.direction == wind::Direction::Y).unwrap();
    let st = &dir.forces[0];
    let h = 20.0 * FT + 50.0 * FT * theta.to_radians().tan();
    let (b, a, dz) = (250.0 * FT, envelope::end_zone(200.0 * FT, h, theta), st.zone[1] - st.zone[0]);
    let tables = &keystone_loads::wind::asce7::tables::velocity_pressure;
    let qkd = 0.85 * tables(keystone_loads::wind::asce7::tables::kz(Exposure::C, h), 1.0, 1.0, 115.0 * MPH);
    assert!((qkd - q * PSF).abs() < 1e-3 * qkd);
    let walls = qkd * dz * ((c[0] - c[3]) * (b - 2.0 * a) + (c[4] - c[7]) * 2.0 * a);
    // Roof: run 100 ft, zone 2 over min(0.5·200, 2.5·20) = 50 ft, zone 3 beyond; rise per run tan θ.
    let (run, x2, t) = (100.0 * FT, 50.0 * FT, theta.to_radians().tan());
    let roof = |c2: f64, c3: f64, w: f64| qkd * t * w * (c2 * x2 + c3 * (run - x2) - c3 * run);
    let roof_total = roof(c[1], c[2], b - 2.0 * a) + roof(c[5], c[6], 2.0 * a);
    if roof_total >= 0.0 {
        assert!((st.force - (walls + roof_total)).abs() < 1e-6 * st.force.abs());
    } else {
        // 28.3.3: not below the walls alone.
        assert!((st.force - walls).abs() < 1e-6 * walls.abs(), "{} vs walls {walls}", st.force);
        assert!(lines.iter().any(|l| l.contains("28.3.3")));
    }
    // Moment of the end zones about the face centre.
    let mt = qkd * dz * ((c[4] - c[7]) - (c[0] - c[3])) * 2.0 * a * (0.5 * b - a);
    assert!((st.torsion - mt).abs() < 1e-6 * mt.abs(), "{} vs {mt}", st.torsion);
    // Wind along X runs along the ridge: Load Case 2 (5/6 with 5E/6E of width a).
    assert!(out.directions[0].trace.steps.iter().any(|s| matches!(s, wind::TraceStep::Note(n) if n.contains("Load Case 2"))));
    let names: Vec<&str> = applied.patterns.iter().map(|&p| m.patterns[p].name.as_str()).collect();
    assert_eq!(names.len(), 2 * 4 * 2 + 2, "{names:?}");
    assert!(names.contains(&"WXa") && names.contains(&"W-YTb") && names.contains(&"WminY"));
    assert!(out.patterns.iter().any(|p| p.set == ForceSet::EnvelopeTorsional));
}

/// The verification building (18 × 18 m, five storeys of 3.5 m: h = 17.5 m
/// ≤ 60 ft and ≤ 18 m) with a flat roof: every generated case balances at
/// the base (forces and torsion); a taller one is refused.
#[test]
fn reactions_balance_and_low_rise_limits() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../verification/building.ksm")).unwrap();
    let doc: serde_json::Value = serde_json::from_str(&text).unwrap();
    let mut m: Model = serde_json::from_value(doc["model"].clone()).unwrap();
    let def = envelope_def(Asce7Envelope::default(), 50.0);
    let (out, applied) = wind::generate(&mut m, &def).unwrap();
    let results = keystone_solver::analyze(&m).unwrap();
    for (k, &case) in applied.cases.iter().enumerate() {
        let loads = storey_loads(&out, &out.patterns[k]);
        let (mut fx, mut fy, mut mz) = (0.0, 0.0, 0.0);
        for (st, l) in out.storeys.storeys.iter().zip(&loads) {
            fx += l.force[0];
            fy += l.force[1];
            mz += st.centre[0] * l.force[1] - st.centre[1] * l.force[0] + l.torsion;
        }
        let CaseResult::Static(s) = &results.cases[&case] else { panic!() };
        let r = s.base_reaction;
        let tol = 1e-6 * (fx.abs() + fy.abs()).max(1.0);
        assert!((r[0] + fx).abs() < tol && (r[1] + fy).abs() < tol, "{}", m.cases[case].name);
        assert!((r[5] + mz).abs() < tol * 18.0, "{}: Mz {} vs {}", m.cases[case].name, r[5], -mz);
    }
    // The torsional case moves the resultant further than the basic one.
    let x = &out.directions[0].forces[4];
    assert!(x.envelope_torsion.abs() > x.torsion.abs());
    // Too tall for the low-rise limits: h ≤ 60 ft and h ≤ the least dimension.
    let tall = templates::space_frame(1, 10.0, 1, 10.0, 4, 3.5);
    let mut tm = tall.clone();
    let e = wind::generate(&mut tm, &def).unwrap_err();
    assert!(e.contains("low-rise") && e.contains("28.1.3"), "{e}");
    // Roof pressures are not combined with it.
    let mut d2 = def.clone();
    d2.roofs = vec![WindRoof::default()];
    assert!(wind::compute(&m, &d2).unwrap_err().contains("envelope procedure"));
}

/// Table 26.10-1, note: in Chapter 28 (envelope procedure), exposure B,
/// Kz = 0.70 below 30 ft — not the lower value of the Kz expression
/// (0.575 at 15 ft). A 60 × 40 ft building with a flat roof 15 ft high.
#[test]
fn exposure_b_below_30_ft_uses_kz_0_70() {
    let mut m = templates::space_frame(1, 60.0 * FT, 1, 40.0 * FT, 1, 15.0 * FT);
    let env = Asce7Envelope { roof_angle: 0.0, ridge_along_x: true, torsion: false };
    let def = WindLoads::new(WindCode::Asce7_22(Asce7Wind { v: 115.0 * MPH, exposure: Exposure::B, ke: Some(1.0), minimum: true, procedure: Asce7Procedure::Envelope(env), ..Default::default() }));
    let (out, _) = wind::generate(&mut m, &def).unwrap();
    let lines = out.trace_lines();
    let kh_line = lines.iter().find(|l| l.contains(": Kh = ")).expect("Kh in the trace");
    let kh: f64 = kh_line.rsplit(" = ").next().unwrap().split_whitespace().next().unwrap().parse().unwrap();
    assert!((kh - 0.70).abs() < 1e-9, "Kh {kh}: {kh_line}");
    assert!(keystone_loads::wind::asce7::tables::kz(Exposure::B, 15.0 * FT) < 0.70, "the expression gives less");
}
