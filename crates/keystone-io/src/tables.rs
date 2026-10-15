//! Tabular views of analysis results in display units (shared by the CLI and the app).

use keystone_core::*;
use keystone_solver::*;
use std::io::Write;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub name: &'static str,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Table {
    pub fn to_csv(&self) -> String {
        let mut out = String::new();
        let line = |cells: &[String]| cells.iter().map(|c| csv_escape(c)).collect::<Vec<_>>().join(",");
        out.push_str(&line(&self.headers));
        out.push('\n');
        for r in &self.rows {
            out.push_str(&line(r));
            out.push('\n');
        }
        out
    }
}

fn csv_escape(s: &str) -> String {
    if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

/// Compact numeric formatting with ~6 significant digits.
pub fn fmt_num(v: f64) -> String {
    if v == 0.0 || v.abs() < 1e-300 {
        return "0".into();
    }
    if !v.is_finite() {
        return if v.is_nan() { "NaN".into() } else if v > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let a = v.abs();
    if (1e-3..1e7).contains(&a) {
        let decimals = (5 - a.log10().floor() as i32).clamp(0, 9) as usize;
        let s = format!("{v:.decimals$}");
        if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
    } else {
        format!("{v:.5e}")
    }
}

/// Every static case and combination, in model order, with display names.
pub fn static_sources(model: &Model, results: &AnalysisResults) -> Vec<(ResultSource, String)> {
    let cases = model
        .cases
        .iter()
        .filter(|(id, _)| results.envelope(ResultSource::Case(*id)).is_some())
        .map(|(id, c)| (ResultSource::Case(id), c.name.clone()));
    let combos = model
        .combos
        .iter()
        .filter(|(id, _)| results.combos.contains_key(id))
        .map(|(id, c)| (ResultSource::Combo(id), c.name.clone()));
    cases.chain(combos).collect()
}

/// (label, result) rows for a source: one row for a static case, Max and Min rows
/// for combinations, response spectrum and time history cases.
fn sides(results: &AnalysisResults, src: ResultSource) -> Vec<(&'static str, &StaticResult)> {
    match results.envelope(src) {
        Some((max, min)) if results.is_envelope(src) => vec![("Max", max), ("Min", min)],
        Some((r, _)) => vec![("", r)],
        None => Vec::new(),
    }
}

fn convert(u: &UnitSystem, values: &[f64], quantities: &[Quantity]) -> Vec<String> {
    values.iter().zip(quantities).map(|(&v, &q)| fmt_num(u.to_display(q, v))).collect()
}

const DISP_Q: [Quantity; 6] = [
    Quantity::Length,
    Quantity::Length,
    Quantity::Length,
    Quantity::Dimensionless,
    Quantity::Dimensionless,
    Quantity::Dimensionless,
];
const FORCE_Q: [Quantity; 6] =
    [Quantity::Force, Quantity::Force, Quantity::Force, Quantity::Moment, Quantity::Moment, Quantity::Moment];

pub fn joint_displacements(model: &Model, results: &AnalysisResults, sources: &[(ResultSource, String)], u: &UnitSystem) -> Table {
    let l = u.label(Quantity::Length);
    let mut headers = vec!["Joint".to_string(), "Output case".into(), "Step".into()];
    headers.extend(["U1", "U2", "U3"].map(|h| format!("{h} ({l})")));
    headers.extend(["R1", "R2", "R3"].map(|h| format!("{h} (rad)")));
    let mut rows = Vec::new();
    for (src, name) in sources {
        for (step, r) in sides(results, *src) {
            for (jid, d) in &r.displacements {
                let mut row = vec![model.joints.name_of(*jid).to_string(), name.clone(), step.to_string()];
                row.extend(convert(u, d, &DISP_Q));
                rows.push(row);
            }
        }
    }
    Table { name: "Joint displacements", headers, rows }
}

pub fn joint_reactions(model: &Model, results: &AnalysisResults, sources: &[(ResultSource, String)], u: &UnitSystem) -> Table {
    let f = u.label(Quantity::Force);
    let m = u.label(Quantity::Moment);
    let mut headers = vec!["Joint".to_string(), "Output case".into(), "Step".into()];
    headers.extend(["F1", "F2", "F3"].map(|h| format!("{h} ({f})")));
    headers.extend(["M1", "M2", "M3"].map(|h| format!("{h} ({m})")));
    let mut rows = Vec::new();
    for (src, name) in sources {
        for (step, r) in sides(results, *src) {
            for (jid, v) in &r.reactions {
                let mut row = vec![model.joints.name_of(*jid).to_string(), name.clone(), step.to_string()];
                row.extend(convert(u, v, &FORCE_Q));
                rows.push(row);
            }
        }
    }
    Table { name: "Joint reactions", headers, rows }
}

pub fn base_reactions(results: &AnalysisResults, sources: &[(ResultSource, String)], u: &UnitSystem) -> Table {
    let f = u.label(Quantity::Force);
    let m = u.label(Quantity::Moment);
    let mut headers = vec!["Output case".to_string(), "Step".into()];
    headers.extend(["Global FX", "Global FY", "Global FZ"].map(|h| format!("{h} ({f})")));
    headers.extend(["Global MX", "Global MY", "Global MZ"].map(|h| format!("{h} ({m})")));
    let mut rows = Vec::new();
    for (src, name) in sources {
        for (step, r) in sides(results, *src) {
            let mut row = vec![name.clone(), step.to_string()];
            row.extend(convert(u, &r.base_reaction, &FORCE_Q));
            rows.push(row);
        }
    }
    Table { name: "Base reactions", headers, rows }
}

pub fn frame_forces(model: &Model, results: &AnalysisResults, sources: &[(ResultSource, String)], u: &UnitSystem) -> Table {
    let f = u.label(Quantity::Force);
    let m = u.label(Quantity::Moment);
    let l = u.label(Quantity::Length);
    let mut headers = vec!["Frame".to_string(), format!("Station ({l})"), "Output case".into(), "Step".into()];
    headers.extend(["P", "V2", "V3"].map(|h| format!("{h} ({f})")));
    headers.extend(["T", "M2", "M3"].map(|h| format!("{h} ({m})")));
    let mut rows = Vec::new();
    for (src, name) in sources {
        for (step, r) in sides(results, *src) {
            for (fid, fr) in &r.frames {
                for (x, forces) in fr.stations.iter().zip(&fr.forces) {
                    let mut row = vec![
                        model.frames.name_of(*fid).to_string(),
                        fmt_num(u.to_display(Quantity::Length, *x)),
                        name.clone(),
                        step.to_string(),
                    ];
                    row.extend(convert(u, forces, &FORCE_Q));
                    rows.push(row);
                }
            }
        }
    }
    Table { name: "Frame forces", headers, rows }
}

pub fn area_forces(model: &Model, results: &AnalysisResults, sources: &[(ResultSource, String)], u: &UnitSystem) -> Table {
    let fl = u.label(Quantity::ForcePerLength);
    let ml = format!("{}-{}/{}", u.force.label(), u.length.label(), u.length.label());
    let mut headers = vec!["Area".to_string(), "Joint".into(), "Output case".into(), "Step".into()];
    headers.extend(["F11", "F22", "F12"].map(|h| format!("{h} ({fl})")));
    headers.extend(["M11", "M22", "M12"].map(|h| format!("{h} ({ml})")));
    headers.extend(["V13", "V23"].map(|h| format!("{h} ({fl})")));
    let q = [
        Quantity::ForcePerLength,
        Quantity::ForcePerLength,
        Quantity::ForcePerLength,
        Quantity::Force,
        Quantity::Force,
        Quantity::Force,
        Quantity::ForcePerLength,
        Quantity::ForcePerLength,
    ];
    let mut rows = Vec::new();
    for (src, name) in sources {
        for (step, r) in sides(results, *src) {
            for (aid, ar) in &r.areas {
                let area = &model.areas[*aid];
                for (k, f) in ar.forces.iter().enumerate() {
                    let joint = area.joints.get(k).map(|&j| model.joints.name_of(j)).unwrap_or("?");
                    let mut row = vec![area.name.clone(), joint.to_string(), name.clone(), step.to_string()];
                    row.extend(convert(u, f, &q));
                    rows.push(row);
                }
            }
        }
    }
    Table { name: "Area forces", headers, rows }
}

pub fn modal_periods(model: &Model, results: &AnalysisResults) -> Table {
    let headers = ["Case", "Mode", "Period (s)", "Frequency (Hz)", "Circ. freq. (rad/s)", "Eigenvalue (rad²/s²)"]
        .map(String::from)
        .to_vec();
    let mut rows = Vec::new();
    for (id, case) in model.cases.iter() {
        if let Some(m) = results.modal(id) {
            for (k, mode) in m.modes.iter().enumerate() {
                rows.push(vec![
                    case.name.clone(),
                    (k + 1).to_string(),
                    fmt_num(mode.period),
                    fmt_num(mode.frequency),
                    fmt_num(mode.circular_frequency),
                    fmt_num(mode.eigenvalue),
                ]);
            }
        }
    }
    Table { name: "Modal periods", headers, rows }
}

pub fn modal_participation(model: &Model, results: &AnalysisResults) -> Table {
    let mut headers: Vec<String> = ["Case", "Mode", "Period (s)"].map(String::from).to_vec();
    headers.extend(["UX", "UY", "UZ", "SumUX", "SumUY", "SumUZ", "RX", "RY", "RZ", "SumRX", "SumRY", "SumRZ"].map(String::from));
    let mut rows = Vec::new();
    for (id, case) in model.cases.iter() {
        if let Some(m) = results.modal(id) {
            for (k, mode) in m.modes.iter().enumerate() {
                let mut row = vec![case.name.clone(), (k + 1).to_string(), fmt_num(mode.period)];
                let r = |v: f64| format!("{v:.4}");
                row.extend(mode.mass_ratio[..3].iter().map(|&v| r(v)));
                row.extend(mode.cumulative_ratio[..3].iter().map(|&v| r(v)));
                row.extend(mode.mass_ratio[3..].iter().map(|&v| r(v)));
                row.extend(mode.cumulative_ratio[3..].iter().map(|&v| r(v)));
                rows.push(row);
            }
        }
    }
    Table { name: "Modal participating mass ratios", headers, rows }
}

pub fn spectrum_modes(model: &Model, results: &AnalysisResults) -> Table {
    let headers = ["Case", "Mode", "Period (s)", "Sa X (g)", "Sa Y (g)", "Sa Z (g)"].map(String::from).to_vec();
    let mut rows = Vec::new();
    for (id, case) in model.cases.iter() {
        if let Some(s) = results.spectrum(id) {
            for (k, m) in s.modes.iter().enumerate() {
                let mut row = vec![case.name.clone(), (k + 1).to_string(), fmt_num(m.period)];
                row.extend(m.acceleration.iter().map(|&a| fmt_num(a)));
                rows.push(row);
            }
        }
    }
    Table { name: "Response spectrum accelerations", headers, rows }
}

/// Most joints listed per case by default in the joint time history table.
pub const DEFAULT_HISTORY_JOINTS: usize = 20;

/// Joints shown by default for a time history case: free joints with assigned
/// joint mass or with joint loads from the case's patterns (at most
/// [`DEFAULT_HISTORY_JOINTS`]); if there are none, the joint with the largest
/// peak translation.
pub fn default_history_joints(model: &Model, results: &AnalysisResults, case: CaseId) -> Vec<JointId> {
    let Some(th) = results.time_history(case) else { return Vec::new() };
    let patterns: Vec<PatternId> = match &model.cases.get(case).map(|c| &c.kind) {
        Some(LoadCaseKind::LinearTimeHistory { loads, .. }) => loads
            .iter()
            .filter_map(|l| match l.source {
                TimeHistorySource::Pattern(p) => Some(p),
                TimeHistorySource::GroundAcceleration { .. } => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    let mut joints: Vec<JointId> = th
        .joint_histories
        .keys()
        .copied()
        .filter(|&j| {
            let Some(joint) = model.joints.get(j) else { return false };
            let free = !joint.restraint.iter().all(|&r| r);
            let loaded = model.joint_loads.iter().any(|l| l.joint == j && patterns.contains(&l.pattern));
            free && (loaded || joint.mass.iter().any(|&m| m > 0.0))
        })
        .take(DEFAULT_HISTORY_JOINTS)
        .collect();
    if joints.is_empty() {
        let peak = |h: &Vec<[f64; 6]>| h.iter().map(|d| (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()).fold(0.0, f64::max);
        if let Some((&j, _)) = th.joint_histories.iter().max_by(|a, b| peak(a.1).total_cmp(&peak(b.1))) {
            joints.push(j);
        }
    }
    joints
}

/// Displacement histories of time history cases. `joints = None` uses
/// [`default_history_joints`] for each case.
pub fn joint_time_histories(model: &Model, results: &AnalysisResults, joints: Option<&[JointId]>, u: &UnitSystem) -> Table {
    let l = u.label(Quantity::Length);
    let mut headers = vec!["Output case".to_string(), "Time (s)".into(), "Joint".into()];
    headers.extend(["U1", "U2", "U3"].map(|h| format!("{h} ({l})")));
    headers.extend(["R1", "R2", "R3"].map(|h| format!("{h} (rad)")));
    let mut rows = Vec::new();
    for (id, case) in model.cases.iter() {
        let Some(th) = results.time_history(id) else { continue };
        let chosen = match joints {
            Some(js) => js.to_vec(),
            None => default_history_joints(model, results, id),
        };
        let series: Vec<(&str, &Vec<[f64; 6]>)> =
            chosen.iter().filter_map(|j| th.joint_histories.get(j).map(|h| (model.joints.name_of(*j), h))).collect();
        for (n, &t) in th.times.iter().enumerate() {
            for (name, h) in &series {
                let mut row = vec![case.name.clone(), fmt_num(t), name.to_string()];
                row.extend(convert(u, &h[n], &DISP_Q));
                rows.push(row);
            }
        }
    }
    Table { name: "Joint time histories", headers, rows }
}

pub fn all_tables(model: &Model, results: &AnalysisResults, u: &UnitSystem) -> Vec<Table> {
    let sources = static_sources(model, results);
    vec![
        joint_displacements(model, results, &sources, u),
        joint_reactions(model, results, &sources, u),
        base_reactions(results, &sources, u),
        frame_forces(model, results, &sources, u),
        area_forces(model, results, &sources, u),
        modal_periods(model, results),
        modal_participation(model, results),
        spectrum_modes(model, results),
        joint_time_histories(model, results, None, u),
    ]
}

/// Writes every table as `<dir>/<table_name>.csv`; returns the files written.
pub fn export_csv(dir: &Path, model: &Model, results: &AnalysisResults, u: &UnitSystem) -> std::io::Result<Vec<std::path::PathBuf>> {
    std::fs::create_dir_all(dir)?;
    let mut written = Vec::new();
    for t in all_tables(model, results, u) {
        if t.rows.is_empty() {
            continue;
        }
        let file = dir.join(format!("{}.csv", t.name.to_lowercase().replace(' ', "_")));
        std::fs::File::create(&file)?.write_all(t.to_csv().as_bytes())?;
        written.push(file);
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_formatting() {
        assert_eq!(fmt_num(0.0), "0");
        assert_eq!(fmt_num(12.5), "12.5");
        assert_eq!(fmt_num(-0.0012345678), "-0.00123457");
        assert_eq!(fmt_num(1234567.0), "1234567");
        assert!(fmt_num(1.5e-7).contains('e'));
    }

    #[test]
    fn tables_from_template() {
        let m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
        let r = analyze(&m).unwrap();
        let tables = all_tables(&m, &r, &UnitSystem::KN_M_C);
        let reactions = tables.iter().find(|t| t.name == "Joint reactions").unwrap();
        assert!(!reactions.rows.is_empty());
        assert!(reactions.to_csv().starts_with("Joint,Output case,Step,F1 (kN)"));
    }

    #[test]
    fn time_history_tables() {
        let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
        let modal = m.cases.find("MODAL").unwrap();
        let f = m.time_functions.insert(TimeFunction {
            name: "PULSE".into(),
            kind: TimeFunctionKind::Sine { period: 0.2, amplitude: 1.0, cycles: 1.0 },
        });
        let case = m.cases.insert(LoadCase {
            name: "TH".into(),
            kind: LoadCaseKind::LinearTimeHistory {
                method: TimeHistoryMethod::ModalSuperposition { modal_case: modal, damping: 0.05 },
                loads: vec![TimeHistoryLoad { source: TimeHistorySource::GroundAcceleration { direction: 0 }, function: f, scale: 0.3 }],
                steps: 50,
                dt: 0.01,
            },
        });
        let r = analyze(&m).unwrap();
        let tables = all_tables(&m, &r, &UnitSystem::KN_M_C);
        let disp = tables.iter().find(|t| t.name == "Joint displacements").unwrap();
        assert_eq!(disp.rows.iter().filter(|row| row[1] == "TH").count(), 2 * m.joints.len());
        let hist = tables.iter().find(|t| t.name == "Joint time histories").unwrap();
        // No joint masses or loads: the joint with the largest motion, at every time.
        assert_eq!(hist.rows.len(), 51);
        assert!(hist.to_csv().starts_with("Output case,Time (s),Joint,U1 (m)"));
        let all: Vec<JointId> = m.joints.ids().collect();
        assert_eq!(joint_time_histories(&m, &r, Some(&all), &UnitSystem::KN_M_C).rows.len(), 51 * all.len());
        assert!(r.time_history(case).is_some());
        // The model with a time history case survives a save/load round trip.
        assert_eq!(crate::from_str(&crate::to_string(&m).unwrap()).unwrap(), m);
    }
}
