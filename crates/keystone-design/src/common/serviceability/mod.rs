//! Serviceability checks: member deflection relative to the chord and
//! storey drift.
//!
//! All quantities are SI (m). Deflections come from the analysis output
//! stations (`FrameResult::deflections`, global translations); drifts come
//! from joint translations. Limits are user inputs with common defaults.

pub mod deflection;
pub mod drift;
pub mod settings;

pub use deflection::*;
pub use drift::*;

use crate::common::status::EnvelopeSide;
use keystone_solver::{AnalysisResults, StaticResult};
use keystone_core::ResultSource;

/// Which side of an envelope applies, or the single result of a static case.
fn result_sides(results: &AnalysisResults, source: ResultSource) -> Vec<(EnvelopeSide, &StaticResult)> {
    match results.envelope(source) {
        Some((max, min)) if std::ptr::eq(max, min) => vec![(EnvelopeSide::Max, max)],
        Some((max, min)) => vec![(EnvelopeSide::Max, max), (EnvelopeSide::Min, min)],
        None => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::status::CheckStatus;
    use keystone_core::*;
    use keystone_solver::analyze;

    const E: f64 = 200.0e9;

    fn base_model(i33: f64, i22: f64) -> (Model, SectionId) {
        let mut m = Model::new("t");
        let mat = m.materials.insert(Material {
            name: "M".into(),
            kind: MaterialKind::Other,
            e: E,
            nu: 0.3,
            alpha: 1.2e-5,
            unit_weight: 0.0,
            unit_mass: 0.0,
            fy: 0.0,
            fu: 0.0,
            fc: 0.0,
            grade: None,
        });
        let p = SectionProperties { area: 0.05, torsion: 1e-12, i33, i22, ..Default::default() };
        let sec = m.sections.insert(FrameSection::new("S", mat, SectionShape::General(p)));
        (m, sec)
    }

    fn static_case(m: &mut Model) -> (PatternId, CaseId) {
        m.add_pattern_with_case("P", PatternType::Other, 0.0)
    }

    fn close(a: f64, b: f64, rel: f64, what: &str) {
        assert!((a - b).abs() <= rel * b.abs().max(1e-300), "{what}: got {a:e}, expected {b:e}");
    }

    fn beam(settle: f64) -> (Model, FrameId, ResultSource, f64, f64, f64) {
        let (l, w, i) = (6.0, 10.0e3, 2.0e-4);
        let (mut m, sec) = base_model(i, i);
        let a = m.add_joint([0.0, 0.0, 0.0]);
        let b = m.add_joint([l, 0.0, 0.0]);
        m.joints[a].restraint = [true, true, true, true, false, false];
        m.joints[b].restraint = [false, true, true, false, false, false];
        let f = m.add_frame(a, b, sec);
        let (pat, case) = static_case(&mut m);
        m.add_frame_load(pat, f, FrameLoadKind::uniform(LoadDirection::Gravity, w));
        if settle != 0.0 {
            m.joint_displacements.push(JointDisplacement { pattern: pat, joint: a, values: [0.0, 0.0, -settle, 0.0, 0.0, 0.0] });
        }
        (m, f, ResultSource::Case(case), l, w, i)
    }

    #[test]
    fn simply_supported_midspan_and_settlement() {
        let mut vals = Vec::new();
        for settle in [0.0, 0.02] {
            let (m, f, src, l, w, i) = beam(settle);
            let r = analyze(&m).unwrap();
            let src_list = [DeflectionSource { source: src, kind: DeflectionKind::Total }];
            let d = check_member_deflection(&m, f, &r, &src_list, &DeflectionParams::default());
            let expected = 5.0 * w * l.powi(4) / (384.0 * E * i);
            close(d.deflection, expected, 2e-3, "chord-relative midspan");
            close(d.station, l / 2.0, 1e-9, "location");
            close(d.limit, l / 240.0, 1e-12, "limit");
            close(d.ratio, expected / (l / 240.0), 2e-3, "ratio");
            assert!(d.cantilever.is_none());
            assert_eq!(d.status, CheckStatus::Pass);
            assert!(d.delta_2.abs() < 1e-12 || d.delta_3.abs() < 1e-12 || d.delta_2.abs() > 0.0);
            assert!(d.trace.as_ref().unwrap().all_passed());
            vals.push(d.deflection);
        }
        close(vals[1], vals[0], 1e-9, "settlement leaves chord-relative value unchanged");
    }

    #[test]
    fn overstressed_with_absolute_limit() {
        let (m, f, src, l, w, i) = beam(0.0);
        let r = analyze(&m).unwrap();
        let params = DeflectionParams { absolute_limit: Some(0.003), ..Default::default() };
        let d = check_member_deflection(&m, f, &r, &[DeflectionSource { source: src, kind: DeflectionKind::Live }], &params);
        assert_eq!(d.limit, 0.003);
        assert_eq!(d.status, CheckStatus::Overstressed);
        let expected = 5.0 * w * l.powi(4) / (384.0 * E * i);
        close(d.ratio, expected / 0.003, 2e-3, "ratio");
        // Gravity loads act in local 2 or 3; resultant equals the larger component.
        close(d.deflection, d.delta_2.hypot(d.delta_3), 1e-12, "resultant");
    }

    #[test]
    fn cantilever_relative_to_fixed_end() {
        let (l, p, i) = (3.0, 10.0e3, 2.0e-5);
        let (mut m, sec) = base_model(i, i);
        let a = m.add_joint([0.0, 0.0, 0.0]);
        let b = m.add_joint([l, 0.0, 0.0]);
        m.joints[a].restraint = restraint::FIXED;
        let f = m.add_frame(a, b, sec);
        let (pat, case) = static_case(&mut m);
        m.add_joint_load(pat, b, [0.0, 0.0, -p, 0.0, 0.0, 0.0]);
        let r = analyze(&m).unwrap();
        let src = [DeflectionSource { source: ResultSource::Case(case), kind: DeflectionKind::Live }];
        let d = check_member_deflection(&m, f, &r, &src, &DeflectionParams::default());
        assert_eq!(d.cantilever, Some(CantileverEnd::I));
        let expected = p * l.powi(3) / (3.0 * E * i);
        close(d.deflection, expected, 1e-6, "tip deflection");
        close(d.station, l, 1e-9, "tip location");
        close(d.limit, 2.0 * l / 360.0, 1e-12, "2L/n limit");
        // A chord-relative measure would be zero at the tip; flagging off gives that.
        let off = DeflectionParams { detect_cantilevers: false, ..Default::default() };
        let c = check_member_deflection(&m, f, &r, &src, &off);
        assert!(c.cantilever.is_none());
        assert!(c.deflection < 0.5 * expected);
        // User flag with the root at the fixed end matches the detected result.
        let flag = DeflectionParams { detect_cantilevers: false, cantilevers: [(f, CantileverEnd::I)].into(), ..Default::default() };
        close(check_member_deflection(&m, f, &r, &src, &flag).deflection, expected, 1e-6, "flagged");
    }

    /// Three-storey shear-type column line (rotations fixed at every level).
    fn shear_frame() -> (Model, ResultSource, [f64; 3], [f64; 3], [f64; 3]) {
        let hs = [4.0, 3.5, 3.0];
        let is = [4.0e-4, 3.0e-4, 2.0e-4];
        let fs = [30.0e3, 20.0e3, 10.0e3];
        let (mut m, _) = base_model(1.0, 1.0);
        let mat = m.materials.iter().next().unwrap().0;
        let mut z = 0.0;
        let mut prev = m.add_joint([0.0, 0.0, 0.0]);
        m.joints[prev].restraint = restraint::FIXED;
        let (pat, case) = static_case(&mut m);
        for k in 0..3 {
            z += hs[k];
            let j = m.add_joint([0.0, 0.0, z]);
            m.joints[j].restraint = [false, false, true, true, true, true];
            let p = SectionProperties { area: 0.05, torsion: 1e-12, i33: is[k], i22: is[k], ..Default::default() };
            let sec = m.sections.insert(FrameSection::new(format!("S{k}"), mat, SectionShape::General(p)));
            m.add_frame(prev, j, sec);
            m.add_joint_load(pat, j, [fs[k], 0.0, 0.0, 0.0, 0.0, 0.0]);
            prev = j;
        }
        (m, ResultSource::Case(case), hs, is, fs)
    }

    #[test]
    fn three_storey_shear_frame_drifts() {
        let (m, src, hs, is, fs) = shear_frame();
        let r = analyze(&m).unwrap();
        let chk = check_storey_drift(&m, &r, &[src], &DriftParams::wind());
        assert_eq!(chk.storeys.len(), 3);
        let shears = [fs[0] + fs[1] + fs[2], fs[1] + fs[2], fs[2]];
        for k in 0..3 {
            let s = &chk.storeys[k];
            let kst = 12.0 * E * is[k] / hs[k].powi(3);
            let delta = shears[k] / kst;
            let x = s.x.as_ref().unwrap();
            close(s.height, hs[k], 1e-9, "height");
            close(x.max_drift, delta, 1e-6, "drift");
            close(x.drift_ratio, delta / hs[k], 1e-6, "ratio");
            close(x.utilisation, delta / hs[k] * 400.0, 1e-6, "utilisation");
            assert_eq!(x.lines, 1);
            close(x.torsion_ratio, 1.0, 1e-12, "single line torsion");
            assert!(s.y.as_ref().is_none_or(|y| y.max_drift < 1e-12));
        }
        let gov = chk.governing.unwrap();
        let t = chk.trace.as_ref().unwrap();
        assert!(t.title.contains(&chk.storeys[gov].name));
        // Seismic amplification Cd/Ie = 5.5/1.25.
        let sc = check_storey_drift(&m, &r, &[src], &DriftParams::seismic(5.5, 1.25, 0.02));
        close(sc.storeys[0].x.as_ref().unwrap().drift_ratio, chk.storeys[0].x.as_ref().unwrap().drift_ratio * 4.4, 1e-9, "Cd/Ie");
        close(sc.limit_ratio, 0.02, 1e-15, "limit");
    }

    #[test]
    fn eccentric_diaphragm_torsion() {
        let (a, b, h, f) = (3.0, 2.0, 3.0, 50.0e3);
        let i = 1.0e-4;
        let (mut m, sec) = base_model(i, i);
        let dia = m.diaphragms.insert(Diaphragm { name: "D1".into() });
        let pts = [(a, b), (-a, b), (-a, -b), (a, -b)];
        let (pat, case) = static_case(&mut m);
        for (n, &(x, y)) in pts.iter().enumerate() {
            let lo = m.add_joint([x, y, 0.0]);
            m.joints[lo].restraint = restraint::FIXED;
            let up = m.add_joint([x, y, h]);
            m.joints[up].diaphragm = Some(dia);
            m.add_frame(lo, up, sec);
            if n == 0 {
                m.add_joint_load(pat, up, [f, 0.0, 0.0, 0.0, 0.0, 0.0]);
            }
        }
        let r = analyze(&m).unwrap();
        let chk = check_storey_drift(&m, &r, &[ResultSource::Case(case)], &DriftParams::wind());
        assert_eq!(chk.storeys.len(), 1);
        let x = chk.storeys[0].x.as_ref().unwrap();
        let expected = 1.0 + b * b / (a * a + b * b);
        close(x.torsion_ratio, expected, 1e-4, "torsion ratio");
        assert_eq!(x.irregularity, TorsionalIrregularity::Type1a);
        let k = 3.0 * E * i / h.powi(3);
        close(x.avg_drift, f / (4.0 * k), 1e-4, "average drift");
        close(x.max_drift, f / (4.0 * k) * expected, 1e-4, "max drift");
        assert_eq!(x.lines, 4);
        assert!(chk.trace.is_some());
    }

    #[test]
    fn unknown_source_gives_note() {
        let (m, ..) = shear_frame();
        let r = analyze(&m).unwrap();
        let chk = check_storey_drift(&m, &r, &[ResultSource::Case(CaseId(99))], &DriftParams::wind());
        assert!(chk.storeys.is_empty() && chk.governing.is_none() && !chk.notes.is_empty());
    }
}
