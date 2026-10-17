//! Live load reduction of design forces: the live load member forces of each
//! member are multiplied by its factor (ASCE 7-22 4.7.2 or EN 1991-1-1
//! 6.3.1.2) and the combinations evaluated again; the analysis results and
//! every other member stay bit for bit the same.

use keystone_core::*;
use keystone_design::common::live_reduction::{reduced_results, trace_section};
use keystone_design::*;
use keystone_loads::live_reduction::{self, ColumnForces, LiveReduction, ReductionCode};
use keystone_solver::{AnalysisResults, FrameResult};

/// 2 × 2 bays (8 m in X, 6 m in Y), three storeys of 3.5 m, two-way floor
/// load areas with 2.4 kPa live load; combinations 1.4D and 1.2D+1.6L.
fn building() -> (Model, AnalysisResults) {
    let mut m = templates::space_frame(2, 8.0, 2, 6.0, 3, 3.5);
    let live = m.patterns.find("LIVE").unwrap();
    m.frame_loads.retain(|l| l.pattern != live);
    for k in 1..=3 {
        let z = 3.5 * k as f64;
        for (x0, y0) in [(0.0, 0.0), (8.0, 0.0), (0.0, 6.0), (8.0, 6.0)] {
            let j: Vec<_> = [[x0, y0], [x0 + 8.0, y0], [x0 + 8.0, y0 + 6.0], [x0, y0 + 6.0]]
                .iter()
                .map(|q| m.joint_at([q[0], q[1], z], 1e-6).unwrap())
                .collect();
            m.add_load_area(j, Distribution::TwoWay, vec![LoadAreaLoad::uniform(live, 2400.0, LoadDirection::Gravity)]);
        }
    }
    keystone_loads::area_to_frame::update(&mut m);
    templates::legacy_test_combinations(&mut m);
    let r = keystone_solver::analyze(&m).unwrap();
    (m, r)
}

fn column(m: &Model, x: f64, y: f64, z: f64) -> FrameId {
    let (jb, jt) = (m.joint_at([x, y, z], 1e-6).unwrap(), m.joint_at([x, y, z + 3.5], 1e-6).unwrap());
    m.frames.iter().find(|(_, f)| f.joint_i == jb && f.joint_j == jt).map(|(id, _)| id).unwrap()
}

fn frame(r: &AnalysisResults, s: ResultSource, f: FrameId) -> &FrameResult {
    &r.envelope(s).unwrap().0.frames[&f]
}

#[test]
fn reduced_design_forces() {
    let (m, results) = building();
    let d = ResultSource::Case(m.cases.find("DEAD").unwrap());
    let l = ResultSource::Case(m.cases.find("LIVE").unwrap());
    let c2 = ResultSource::Combo(m.combos.find("1.2D+1.6L").unwrap());
    let c1 = ResultSource::Combo(m.combos.find("1.4D").unwrap());
    let col = column(&m, 8.0, 6.0, 0.0);
    // ASCE 7-22, all forces: interior base column, KLL·AT = 4·144 = 576 m².
    let s = LiveReduction { column_forces: ColumnForces::All, ..LiveReduction::default() };
    let red = live_reduction::compute(&m, &s);
    let k = 0.25 + 4.57 / 24.0;
    assert!((red.members[&col].floor - k).abs() < 1e-12);
    let out = reduced_results(&m, &results, &red);
    for (st, (fd, fl)) in frame(&out, c2, col).forces.iter().zip(frame(&results, d, col).forces.iter().zip(&frame(&results, l, col).forces)) {
        for c in 0..6 {
            let want = 1.2 * fd[c] + 1.6 * k * fl[c];
            assert!((st[c] - want).abs() <= 1e-9 * (1.0 + want.abs()), "{c}: {} vs {want}", st[c]);
        }
    }
    // The live case itself is reduced, the dead load combination and the
    // deflections are not, nor is the analysis.
    assert!((frame(&out, l, col).forces[0][0] - k * frame(&results, l, col).forces[0][0]).abs() < 1e-6);
    assert_eq!(frame(&out, c1, col), frame(&results, c1, col));
    assert_eq!(frame(&out, c2, col).deflections, frame(&results, c2, col).deflections);
    assert_eq!(out.cases[&m.cases.find("DEAD").unwrap()], results.cases[&m.cases.find("DEAD").unwrap()]);
    // A frame without reduction (edge beam: 2·15 m² < 37.16 m²) is unchanged bit for bit.
    let (ja, jb) = (m.joint_at([0.0, 0.0, 3.5], 1e-6).unwrap(), m.joint_at([8.0, 0.0, 3.5], 1e-6).unwrap());
    let edge = m.frames.iter().find(|(_, f)| f.joint_i == ja && f.joint_j == jb).map(|(id, _)| id).unwrap();
    assert!(!red.members.contains_key(&edge) || red.members[&edge].floor == 1.0);
    assert_eq!(frame(&out, c2, edge), frame(&results, c2, edge));

    // Axial force only (the default): moments of the live case unreduced.
    let red = live_reduction::compute(&m, &LiveReduction::default());
    let out = reduced_results(&m, &results, &red);
    let (fr, fo) = (frame(&out, l, col), frame(&results, l, col));
    assert!((fr.forces[0][0] - k * fo.forces[0][0]).abs() < 1e-6);
    assert_eq!(fr.forces[0][5], fo.forces[0][5]);

    // The check-sheet section names the code and the factor.
    let sec = trace_section(&red, col).unwrap();
    assert!(sec.heading.contains("ASCE 7-22"));
    assert!(sec.steps.iter().any(|st| matches!(st, common::trace::TraceStep::Value { symbol, value, .. } if symbol == "L/L0" && (value - k).abs() < 1e-12)));

    // EN 1991-1-1: αn = (2 + 0.7)/3 = 0.9 on the axial force of the base column.
    let red = live_reduction::compute(&m, &LiveReduction::for_code(ReductionCode::En1991_1_1));
    let out = reduced_results(&m, &results, &red);
    let p = frame(&out, c2, col).forces[0][0];
    let want = 1.2 * frame(&results, d, col).forces[0][0] + 1.6 * 0.9 * frame(&results, l, col).forces[0][0];
    assert!((p - want).abs() <= 1e-9 * want.abs(), "{p} vs {want}");
}

#[test]
fn settings_in_the_file_only_when_on() {
    let off = DesignSettings::default();
    let text = serde_json::to_string(&off).unwrap();
    assert!(!text.contains("live_reduction"));
    let mut on = DesignSettings { live_reduction: Some(LiveReduction::for_code(ReductionCode::En1991_1_1)), ..DesignSettings::default() };
    on.live_reduction.as_mut().unwrap().members.insert(FrameId(3), live_reduction::MemberInput { area: Some(20.0), ..Default::default() });
    let back: DesignSettings = serde_json::from_str(&serde_json::to_string(&on).unwrap()).unwrap();
    assert_eq!(back, on);
    // Old settings (no field) read as off.
    let old: DesignSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(old.live_reduction, None);
}
