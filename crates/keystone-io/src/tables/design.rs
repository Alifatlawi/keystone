//! Tables of serviceability check results (member deflections, storey drifts)
//! in display units, in the style of [`crate::tables::results`].

use crate::tables::results::{Table, TableFmt, fmt_num};
use keystone_core::{Model, Quantity, UnitSystem};
use keystone_design::{CheckStatus, EnvelopeSide};
use keystone_design::common::member_rows::MemberRow;
use keystone_design::common::serviceability::{
    CantileverEnd, DirectionDrift, DriftCheck, MemberDeflection,
};

fn step(side: EnvelopeSide) -> &'static str {
    match side {
        EnvelopeSide::Max => "Max",
        EnvelopeSide::Min => "Min",
    }
}

/// A design table (`name` is e.g. "Steel design"): one row per designed frame
/// with the governing ratio, check, combination and station. Required concrete
/// steel areas are in m² (Av/s in m²/m).
pub fn member_design(
    name: &'static str,
    rows: &[MemberRow],
    code: &str,
    model: &Model,
    u: &UnitSystem,
) -> Table {
    let l = u.label(Quantity::Length);
    let headers: Vec<String> = [
        "Frame".to_string(),
        "Section".into(),
        "Code".into(),
        "Type".into(),
        "Status".into(),
        "Ratio".into(),
        "Governing check".into(),
        "Combination".into(),
        format!("Station ({l})"),
        "As top (m2)".into(),
        "As bottom (m2)".into(),
        "Av/s (m2/m)".into(),
        "Rho".into(),
        "Notes".into(),
    ]
    .into();
    let opt = |v: Option<f64>| v.map(fmt_num).unwrap_or_default();
    let rows = rows
        .iter()
        .map(|r| {
            vec![
                r.frame_name.clone(),
                r.section_name.clone(),
                code.to_string(),
                r.kind.label().to_string(),
                match &r.status {
                    CheckStatus::NotSupported(why) => format!("Not supported: {why}"),
                    s => s.label().to_string(),
                },
                opt(r.color_ratio),
                r.governing.clone(),
                r.source
                    .map(|s| model.source_name(s).to_string())
                    .unwrap_or_default(),
                opt(r.station.map(|v| u.to_display(Quantity::Length, v))),
                opt(r.as_top),
                opt(r.as_bottom),
                opt(r.av_s),
                opt(r.rho),
                r.notes.join("; "),
            ]
        })
        .collect();
    Table {
        name,
        headers,
        rows,
    }
}

/// "Member deflections": one row per checked frame.
pub fn member_deflections(checks: &[MemberDeflection], u: impl Into<TableFmt>) -> Table {
    let t: TableFmt = u.into();
    let u = &t.units;
    let l = u.label(Quantity::Length);
    let dl = u.label(t.translation());
    let headers: Vec<String> = [
        "Frame".to_string(),
        format!("Length ({l})"),
        "Type".into(),
        "Output case".into(),
        "Step".into(),
        "Load kind".into(),
        format!("Station ({l})"),
        format!("Delta2 ({dl})"),
        format!("Delta3 ({dl})"),
        format!("Delta ({dl})"),
        format!("Limit ({dl})"),
        "Limit L/n".into(),
        "Ratio".into(),
        "Status".into(),
    ]
    .into();
    let d = |v: f64| t.si(Quantity::Length, v);
    let dd = |v: f64| t.si(t.translation(), v);
    let rows = checks
        .iter()
        .map(|c| {
            let checked = c.source.is_some();
            let blank = |s: String| if checked { s } else { String::new() };
            vec![
                c.frame_name.clone(),
                d(c.length),
                match c.cantilever {
                    None => "Beam",
                    Some(CantileverEnd::I) => "Cantilever (root i)",
                    Some(CantileverEnd::J) => "Cantilever (root j)",
                }
                .into(),
                c.source_name.clone(),
                c.side.map(|s| step(s).to_string()).unwrap_or_default(),
                c.kind.map(|k| k.label().to_string()).unwrap_or_default(),
                blank(d(c.station)),
                blank(dd(c.delta_2)),
                blank(dd(c.delta_3)),
                blank(dd(c.deflection)),
                blank(dd(c.limit)),
                blank(t.plain(c.divisor)),
                blank(t.num(Quantity::Dimensionless, c.ratio)),
                match &c.status {
                    CheckStatus::NotSupported(why) => format!("Not supported: {why}"),
                    s => s.label().to_string(),
                },
            ]
        })
        .collect();
    Table {
        name: "Member deflections",
        headers,
        rows,
    }
}

/// "Storey drifts": one row per storey, output case, step and direction.
pub fn storey_drifts(check: &DriftCheck, u: impl Into<TableFmt>) -> Table {
    let t: TableFmt = u.into();
    let u = &t.units;
    let l = u.label(Quantity::Length);
    let dl = u.label(t.translation());
    let headers: Vec<String> = [
        "Storey".to_string(),
        format!("Elevation ({l})"),
        format!("Height ({l})"),
        "Output case".into(),
        "Step".into(),
        "Direction".into(),
        format!("Max drift ({dl})"),
        format!("Avg drift ({dl})"),
        "Drift ratio".into(),
        "Allowable ratio".into(),
        "Utilisation".into(),
        "Max/Avg".into(),
        "Torsional irregularity".into(),
        "Lower joint".into(),
        "Upper joint".into(),
        "Status".into(),
    ]
    .into();
    let d = |v: f64| t.si(Quantity::Length, v);
    let drift = |v: f64| t.si(t.translation(), v);
    let mut rows = Vec::new();
    for s in &check.storeys {
        let dirs: [(&str, &Option<DirectionDrift>); 2] = [("X", &s.x), ("Y", &s.y)];
        for (name, dd) in dirs {
            let Some(dd) = dd else { continue };
            rows.push(vec![
                s.name.clone(),
                d(s.z_top),
                d(s.height),
                s.source_name.clone(),
                step(s.side).into(),
                name.into(),
                drift(dd.max_drift),
                drift(dd.avg_drift),
                t.plain(dd.drift_ratio),
                t.plain(check.limit_ratio),
                t.num(Quantity::Dimensionless, dd.utilisation),
                t.num(Quantity::Dimensionless, dd.torsion_ratio),
                dd.irregularity.label().into(),
                dd.lower_name.clone(),
                dd.upper_name.clone(),
                if dd.utilisation <= 1.0 {
                    "OK".into()
                } else {
                    "Exceeds limit".into()
                },
            ]);
        }
    }
    Table {
        name: "Storey drifts",
        headers,
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::*;
    use keystone_design::common::serviceability::*;
    use keystone_solver::analyze;

    fn model() -> (Model, CaseId) {
        let mut m = Model::new("t");
        let mat = m.materials.insert(Material {
            name: "M".into(),
            kind: MaterialKind::Other,
            e: 200.0e9,
            nu: 0.3,
            alpha: 1.2e-5,
            unit_weight: 0.0,
            unit_mass: 0.0,
            fy: 0.0,
            fu: 0.0,
            fc: 0.0,
            grade: None,
        });
        let p = SectionProperties {
            area: 0.05,
            torsion: 1e-12,
            i33: 2e-4,
            i22: 2e-4,
            ..Default::default()
        };
        let sec = m
            .sections
            .insert(FrameSection::new("S", mat, SectionShape::General(p)));
        let (pat, case) = m.add_pattern_with_case("LIVE", PatternType::Other, 0.0);
        let mut prev = m.add_joint([0.0, 0.0, 0.0]);
        m.joints[prev].restraint = restraint::FIXED;
        for k in 1..=2 {
            let j = m.add_joint([0.0, 0.0, 3.0 * k as f64]);
            m.joints[j].restraint = [false, false, true, true, true, true];
            m.add_frame(prev, j, sec);
            m.add_joint_load(pat, j, [10.0e3, 0.0, 0.0, 0.0, 0.0, 0.0]);
            prev = j;
        }
        (m, case)
    }

    #[test]
    fn deflection_table_headers_and_rows() {
        let (m, case) = model();
        let r = analyze(&m).unwrap();
        let src = [DeflectionSource {
            source: ResultSource::Case(case),
            kind: DeflectionKind::Live,
        }];
        let checks = check_deflections(&m, &r, &src, &DeflectionParams::default(), None);
        let t = member_deflections(&checks, &m.display_units);
        assert_eq!(t.name, "Member deflections");
        assert_eq!(t.headers.len(), 14);
        assert_eq!(t.headers[0], "Frame");
        assert!(t.headers[1].starts_with("Length ("));
        assert_eq!(t.rows.len(), 2);
        assert!(t.rows.iter().all(|r| r.len() == 14));
        assert_eq!(t.rows[0][3], "LIVE");
        assert_eq!(t.rows[0][5], "Live");
        assert!(t.to_csv().lines().count() == 3);
    }

    #[test]
    fn drift_table_headers_and_rows() {
        let (m, case) = model();
        let r = analyze(&m).unwrap();
        let chk = check_storey_drift(&m, &r, &[ResultSource::Case(case)], &DriftParams::wind());
        let t = storey_drifts(&chk, &m.display_units);
        assert_eq!(t.name, "Storey drifts");
        assert_eq!(t.headers.len(), 16);
        assert_eq!(t.headers[10], "Utilisation");
        // Two storeys, X and Y rows each.
        assert_eq!(t.rows.len(), 4);
        assert!(t.rows.iter().all(|r| r.len() == 16));
        assert_eq!(t.rows[0][0], "Storey 1");
        assert_eq!(t.rows[0][5], "X");
        assert_eq!(t.rows[1][5], "Y");
    }
}
