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

/// How the numbers of a table are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Style {
    /// CSV files and the command line: about six significant digits,
    /// displacements in the base length unit and rotations in rad (the
    /// output of earlier versions, unchanged).
    #[default]
    Export,
    /// On screen: the display unit and decimal places of each quantity
    /// ([`UnitSystem::format`]), displacements and rotations in their own
    /// units, never in exponent notation.
    Display,
    /// Spreadsheet exchange (table export to Excel and CSV): the units of
    /// the screen (displacements and rotations in their own units, as in
    /// [`Style::Display`]) with about six significant digits, so the numbers
    /// keep their precision and the headers say what they are.
    Exchange,
}

/// Display units and [`Style`] of a table. A `&UnitSystem` converts to the
/// export style, so the table functions take either.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TableFmt {
    pub units: UnitSystem,
    pub style: Style,
}

impl From<&UnitSystem> for TableFmt {
    fn from(u: &UnitSystem) -> Self {
        Self { units: *u, style: Style::Export }
    }
}

impl TableFmt {
    /// The on-screen style.
    pub fn display(u: &UnitSystem) -> Self {
        Self { units: *u, style: Style::Display }
    }

    /// Quantity of translations: displacements on screen, lengths in exports.
    pub fn translation(&self) -> Quantity {
        match self.style {
            Style::Export => Quantity::Length,
            Style::Display | Style::Exchange => Quantity::Displacement,
        }
    }

    /// Quantity of rotations: their own unit on screen, rad in exports.
    pub fn rotation(&self) -> Quantity {
        match self.style {
            Style::Export => Quantity::Dimensionless,
            Style::Display | Style::Exchange => Quantity::Rotation,
        }
    }

    /// Unit label of the rotation columns.
    pub fn rotation_label(&self) -> String {
        match self.style {
            Style::Export => "rad".into(),
            Style::Display | Style::Exchange => self.units.label(Quantity::Rotation),
        }
    }

    /// The six quantities of a joint displacement row.
    fn displacements(&self) -> [Quantity; 6] {
        let (d, r) = (self.translation(), self.rotation());
        [d, d, d, r, r, r]
    }

    /// A value already in display units.
    pub fn num(&self, q: Quantity, v: f64) -> String {
        match self.style {
            Style::Export | Style::Exchange => fmt_num(v),
            Style::Display => self.units.format_display(q, v),
        }
    }

    /// An SI value in display units.
    pub fn si(&self, q: Quantity, si: f64) -> String {
        self.num(q, self.units.to_display(q, si))
    }

    /// A value without a unit category of its own (periods, frequencies,
    /// accelerations, times): six significant digits.
    pub fn plain(&self, v: f64) -> String {
        match self.style {
            Style::Export | Style::Exchange => fmt_num(v),
            Style::Display => keystone_core::units::fmt_sig(v, 6),
        }
    }

    /// A result in display units after [`denoise`] against the peak of its quantity.
    pub fn result(&self, v: f64, peak: f64, q: Quantity) -> String {
        match self.style {
            Style::Export | Style::Exchange => fmt_result(v, peak, q),
            Style::Display => fmt_display(&self.units, v, peak, q),
        }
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

/// Results smaller than this fraction of the largest magnitude of the same
/// quantity in a table or diagram are round-off and shown as 0.
pub const NOISE_REL: f64 = 1e-9;
/// Forces, moments and stresses below this value in display units are shown as 0.
pub const FORCE_NOISE_ABS: f64 = 1e-6;

fn force_like(q: Quantity) -> bool {
    matches!(q, Quantity::Force | Quantity::Moment | Quantity::ForcePerLength | Quantity::Pressure | Quantity::Stress)
}

/// A display value with numerical noise set to 0 (and never −0): |v| below
/// [`NOISE_REL`] × `peak` (the largest |value| of the same quantity in the
/// table or diagram, display units), or below [`FORCE_NOISE_ABS`] for forces.
pub fn denoise(v: f64, peak: f64, q: Quantity) -> f64 {
    let a = v.abs();
    if a == 0.0 || a < NOISE_REL * peak.abs() || (force_like(q) && a < FORCE_NOISE_ABS) {
        0.0
    } else {
        v
    }
}

/// [`fmt_num`] of a display value after [`denoise`].
pub fn fmt_result(v: f64, peak: f64, q: Quantity) -> String {
    fmt_num(denoise(v, peak, q))
}

/// A display value of `q` after [`denoise`], with the unit's decimal
/// places and no exponent ([`UnitSystem::format_display`]): the on-screen
/// form of [`fmt_result`] for viewport labels, panels and tables.
pub fn fmt_display(u: &UnitSystem, v: f64, peak: f64, q: Quantity) -> String {
    u.format_display(q, denoise(v, peak, q))
}

/// Rows of a result table, formatted once all values are known so that
/// round-off can be judged against the largest value of each quantity.
/// Leading text cells and (display value, quantity) cells of one row.
type NumRow = (Vec<String>, Vec<(f64, Quantity)>);

struct NumRows {
    fmt: TableFmt,
    rows: Vec<NumRow>,
    peaks: Vec<(Quantity, f64)>,
}

impl NumRows {
    fn new(fmt: TableFmt) -> Self {
        Self { fmt, rows: Vec::new(), peaks: Vec::new() }
    }

    fn push(&mut self, u: &UnitSystem, prefix: Vec<String>, values: &[f64], quantities: &[Quantity]) {
        let vals: Vec<(f64, Quantity)> = values.iter().zip(quantities).map(|(&v, &q)| (u.to_display(q, v), q)).collect();
        for &(v, q) in &vals {
            if !v.is_finite() {
                continue;
            }
            match self.peaks.iter_mut().find(|p| p.0 == q) {
                Some(p) => p.1 = p.1.max(v.abs()),
                None => self.peaks.push((q, v.abs())),
            }
        }
        self.rows.push((prefix, vals));
    }

    fn finish(self) -> Vec<Vec<String>> {
        let peaks = self.peaks;
        let fmt = self.fmt;
        let peak = |q: Quantity| peaks.iter().find(|p| p.0 == q).map_or(0.0, |p| p.1);
        self.rows
            .into_iter()
            .map(|(mut row, vals)| {
                row.extend(vals.into_iter().map(|(v, q)| fmt.result(v, peak(q), q)));
                row
            })
            .collect()
    }
}

const FORCE_Q: [Quantity; 6] =
    [Quantity::Force, Quantity::Force, Quantity::Force, Quantity::Moment, Quantity::Moment, Quantity::Moment];

pub fn joint_displacements(model: &Model, results: &AnalysisResults, sources: &[(ResultSource, String)], u: impl Into<TableFmt>) -> Table {
    let t: TableFmt = u.into();
    let u = &t.units;
    let (l, r) = (u.label(t.translation()), t.rotation_label());
    let mut headers = vec!["Joint".to_string(), "Output case".into(), "Step".into()];
    headers.extend(["U1", "U2", "U3"].map(|h| format!("{h} ({l})")));
    headers.extend(["R1", "R2", "R3"].map(|h| format!("{h} ({r})")));
    let mut rows = NumRows::new(t);
    for (src, name) in sources {
        for (step, r) in sides(results, *src) {
            for (jid, d) in &r.displacements {
                rows.push(u, vec![model.joints.name_of(*jid).to_string(), name.clone(), step.to_string()], d, &t.displacements());
            }
        }
    }
    Table { name: "Joint displacements", headers, rows: rows.finish() }
}

pub fn joint_reactions(model: &Model, results: &AnalysisResults, sources: &[(ResultSource, String)], u: impl Into<TableFmt>) -> Table {
    joint_reactions_in(model, results, sources, u, false)
}

/// Joint reactions in global axes, or (`local`) in each joint's local axes
/// 1, 2, 3 (joints without local axes: the global axes).
pub fn joint_reactions_in(model: &Model, results: &AnalysisResults, sources: &[(ResultSource, String)], u: impl Into<TableFmt>, local: bool) -> Table {
    let t: TableFmt = u.into();
    let u = &t.units;
    let f = u.label(Quantity::Force);
    let m = u.label(Quantity::Moment);
    let mut headers = vec!["Joint".to_string(), "Output case".into(), "Step".into()];
    headers.extend(["F1", "F2", "F3"].map(|h| format!("{h} ({f})")));
    headers.extend(["M1", "M2", "M3"].map(|h| format!("{h} ({m})")));
    let mut rows = NumRows::new(t);
    for (src, name) in sources {
        for (step, r) in sides(results, *src) {
            for (jid, v) in &r.reactions {
                let v = match (local, model.joints.get(*jid)) {
                    (true, Some(j)) => j.to_local6(v),
                    _ => *v,
                };
                rows.push(u, vec![model.joints.name_of(*jid).to_string(), name.clone(), step.to_string()], &v, &FORCE_Q);
            }
        }
    }
    let name = if local { "Joint reactions (joint local axes)" } else { "Joint reactions" };
    Table { name, headers, rows: rows.finish() }
}

/// Forces the joint constraints exert on their joints (global axes).
pub fn joint_constraint_forces(model: &Model, results: &AnalysisResults, sources: &[(ResultSource, String)], u: impl Into<TableFmt>) -> Table {
    let t: TableFmt = u.into();
    let u = &t.units;
    let f = u.label(Quantity::Force);
    let m = u.label(Quantity::Moment);
    let mut headers = vec!["Joint".to_string(), "Output case".into(), "Step".into()];
    headers.extend(["F1", "F2", "F3"].map(|h| format!("{h} ({f})")));
    headers.extend(["M1", "M2", "M3"].map(|h| format!("{h} ({m})")));
    let mut rows = NumRows::new(t);
    for (src, name) in sources {
        for (step, r) in sides(results, *src) {
            for (jid, v) in &r.constraint_forces {
                rows.push(u, vec![model.joints.name_of(*jid).to_string(), name.clone(), step.to_string()], v, &FORCE_Q);
            }
        }
    }
    Table { name: "Joint constraint forces", headers, rows: rows.finish() }
}

/// Line spring forces per unit length along each frame with line springs
/// (frame local axes, the springs' force on the frame).
pub fn line_spring_forces(model: &Model, results: &AnalysisResults, sources: &[(ResultSource, String)], u: impl Into<TableFmt>) -> Table {
    let t: TableFmt = u.into();
    let u = &t.units;
    let fl = u.label(Quantity::ForcePerLength);
    let ml = format!("{}-{}/{}", u.force.label(), u.length.label(), u.length.label());
    let l = u.label(Quantity::Length);
    let mut headers = vec!["Frame".to_string(), format!("Station ({l})"), "Output case".into(), "Step".into()];
    headers.extend(["q1", "q2", "q3"].map(|h| format!("{h} ({fl})")));
    headers.extend(["m1", "m2", "m3"].map(|h| format!("{h} ({ml})")));
    let q = [Quantity::ForcePerLength, Quantity::ForcePerLength, Quantity::ForcePerLength, Quantity::Force, Quantity::Force, Quantity::Force];
    let mut rows = NumRows::new(t);
    for (src, name) in sources {
        for (step, r) in sides(results, *src) {
            for (fid, s) in &r.line_springs {
                let Some(fr) = r.frames.get(fid) else { continue };
                for (x, v) in fr.stations.iter().zip(&s.per_length) {
                    let prefix = vec![model.frames.name_of(*fid).to_string(), t.si(Quantity::Length, *x), name.clone(), step.to_string()];
                    rows.push(u, prefix, v, &q);
                }
            }
        }
    }
    Table { name: "Line spring forces", headers, rows: rows.finish() }
}

/// Area spring forces per unit area on each analysis element (area local
/// axes, the springs' force on the area).
pub fn area_spring_forces(model: &Model, results: &AnalysisResults, sources: &[(ResultSource, String)], u: impl Into<TableFmt>) -> Table {
    let t: TableFmt = u.into();
    let u = &t.units;
    let p = u.label(Quantity::Pressure);
    let mut headers = vec!["Area".to_string(), "Element".into(), "Output case".into(), "Step".into()];
    headers.extend(["s1", "s2", "s3"].map(|h| format!("{h} ({p})")));
    let mut rows = NumRows::new(t);
    for (src, name) in sources {
        for (step, r) in sides(results, *src) {
            for (aid, s) in &r.area_springs {
                for (k, v) in s.per_area.iter().enumerate() {
                    let prefix = vec![model.areas.name_of(*aid).to_string(), (k + 1).to_string(), name.clone(), step.to_string()];
                    rows.push(u, prefix, v, &[Quantity::Pressure; 3]);
                }
            }
        }
    }
    Table { name: "Area spring forces", headers, rows: rows.finish() }
}

fn mean_position(model: &Model, joints: &[JointId]) -> [f64; 3] {
    let n = joints.len().max(1) as f64;
    std::array::from_fn(|k| joints.iter().filter_map(|j| model.joints.get(*j)).map(|j| j.position[k]).sum::<f64>() / n)
}

/// The point a frame's spring resultant is reported about: its middle.
pub fn frame_spring_centre(model: &Model, f: FrameId) -> [f64; 3] {
    model.frames.get(f).map_or([0.0; 3], |fr| mean_position(model, &[fr.joint_i, fr.joint_j]))
}

/// The point an area's spring resultant is reported about: the mean of its
/// corners.
pub fn area_spring_centre(model: &Model, a: AreaId) -> [f64; 3] {
    model.areas.get(a).map_or([0.0; 3], |ar| mean_position(model, &ar.joints))
}

/// The resultant of each object's springs (global axes, moments about the
/// middle of the frame or the mean of the area's corners).
pub fn spring_resultants(model: &Model, results: &AnalysisResults, sources: &[(ResultSource, String)], u: impl Into<TableFmt>) -> Table {
    let t: TableFmt = u.into();
    let u = &t.units;
    let f = u.label(Quantity::Force);
    let m = u.label(Quantity::Moment);
    let mut headers = vec!["Object".to_string(), "Output case".into(), "Step".into()];
    headers.extend(["FX", "FY", "FZ"].map(|h| format!("{h} ({f})")));
    headers.extend(["MX", "MY", "MZ"].map(|h| format!("{h} ({m})")));
    let mut rows = NumRows::new(t);
    for (src, name) in sources {
        for (step, r) in sides(results, *src) {
            for (fid, s) in &r.line_springs {
                let v = resultant_about(&s.total, frame_spring_centre(model, *fid));
                rows.push(u, vec![format!("Frame {}", model.frames.name_of(*fid)), name.clone(), step.to_string()], &v, &FORCE_Q);
            }
            for (aid, s) in &r.area_springs {
                let v = resultant_about(&s.total, area_spring_centre(model, *aid));
                rows.push(u, vec![format!("Area {}", model.areas.name_of(*aid)), name.clone(), step.to_string()], &v, &FORCE_Q);
            }
        }
    }
    Table { name: "Spring resultants", headers, rows: rows.finish() }
}

pub fn base_reactions(results: &AnalysisResults, sources: &[(ResultSource, String)], u: impl Into<TableFmt>) -> Table {
    let t: TableFmt = u.into();
    let u = &t.units;
    let f = u.label(Quantity::Force);
    let m = u.label(Quantity::Moment);
    let mut headers = vec!["Output case".to_string(), "Step".into()];
    headers.extend(["Global FX", "Global FY", "Global FZ"].map(|h| format!("{h} ({f})")));
    headers.extend(["Global MX", "Global MY", "Global MZ"].map(|h| format!("{h} ({m})")));
    let mut rows = NumRows::new(t);
    for (src, name) in sources {
        for (step, r) in sides(results, *src) {
            rows.push(u, vec![name.clone(), step.to_string()], &r.base_reaction, &FORCE_Q);
        }
    }
    Table { name: "Base reactions", headers, rows: rows.finish() }
}

pub fn frame_forces(model: &Model, results: &AnalysisResults, sources: &[(ResultSource, String)], u: impl Into<TableFmt>) -> Table {
    let t: TableFmt = u.into();
    let u = &t.units;
    let f = u.label(Quantity::Force);
    let m = u.label(Quantity::Moment);
    let l = u.label(Quantity::Length);
    let mut headers = vec!["Frame".to_string(), format!("Station ({l})"), "Output case".into(), "Step".into()];
    headers.extend(["P", "V2", "V3"].map(|h| format!("{h} ({f})")));
    headers.extend(["T", "M2", "M3"].map(|h| format!("{h} ({m})")));
    let mut rows = NumRows::new(t);
    for (src, name) in sources {
        for (step, r) in sides(results, *src) {
            for (fid, fr) in &r.frames {
                for (x, forces) in fr.stations.iter().zip(&fr.forces) {
                    let prefix = vec![
                        model.frames.name_of(*fid).to_string(),
                        t.si(Quantity::Length, *x),
                        name.clone(),
                        step.to_string(),
                    ];
                    rows.push(u, prefix, forces, &FORCE_Q);
                }
            }
        }
    }
    Table { name: "Frame forces", headers, rows: rows.finish() }
}

pub fn area_forces(model: &Model, results: &AnalysisResults, sources: &[(ResultSource, String)], u: impl Into<TableFmt>) -> Table {
    let t: TableFmt = u.into();
    let u = &t.units;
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
    let mut rows = NumRows::new(t);
    for (src, name) in sources {
        for (step, r) in sides(results, *src) {
            for (aid, ar) in &r.areas {
                let area = &model.areas[*aid];
                for (k, f) in ar.forces.iter().enumerate() {
                    let joint = area.joints.get(k).map(|&j| model.joints.name_of(j)).unwrap_or("?");
                    rows.push(u, vec![area.name.clone(), joint.to_string(), name.clone(), step.to_string()], f, &q);
                }
            }
        }
    }
    Table { name: "Area forces", headers, rows: rows.finish() }
}

pub fn modal_periods(model: &Model, results: &AnalysisResults) -> Table {
    modal_periods_in(model, results, Style::Export)
}

/// [`modal_periods`] in a [`Style`].
pub fn modal_periods_in(model: &Model, results: &AnalysisResults, style: Style) -> Table {
    let t = TableFmt { units: UnitSystem::default(), style };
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
                    t.plain(mode.period),
                    t.plain(mode.frequency),
                    t.plain(mode.circular_frequency),
                    t.plain(mode.eigenvalue),
                ]);
            }
        }
    }
    Table { name: "Modal periods", headers, rows }
}

pub fn modal_participation(model: &Model, results: &AnalysisResults) -> Table {
    modal_participation_in(model, results, Style::Export)
}

/// [`modal_participation`] in a [`Style`].
pub fn modal_participation_in(model: &Model, results: &AnalysisResults, style: Style) -> Table {
    let t = TableFmt { units: UnitSystem::default(), style };
    let mut headers: Vec<String> = ["Case", "Mode", "Period (s)"].map(String::from).to_vec();
    headers.extend(["UX", "UY", "UZ", "SumUX", "SumUY", "SumUZ", "RX", "RY", "RZ", "SumRX", "SumRY", "SumRZ"].map(String::from));
    let mut rows = Vec::new();
    for (id, case) in model.cases.iter() {
        if let Some(m) = results.modal(id) {
            for (k, mode) in m.modes.iter().enumerate() {
                let mut row = vec![case.name.clone(), (k + 1).to_string(), t.plain(mode.period)];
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
    spectrum_modes_in(model, results, Style::Export)
}

/// [`spectrum_modes`] in a [`Style`].
pub fn spectrum_modes_in(model: &Model, results: &AnalysisResults, style: Style) -> Table {
    let t = TableFmt { units: UnitSystem::default(), style };
    let headers = ["Case", "Mode", "Period (s)", "Sa X (g)", "Sa Y (g)", "Sa Z (g)"].map(String::from).to_vec();
    let mut rows = Vec::new();
    for (id, case) in model.cases.iter() {
        if let Some(s) = results.spectrum(id) {
            for (k, m) in s.modes.iter().enumerate() {
                let mut row = vec![case.name.clone(), (k + 1).to_string(), t.plain(m.period)];
                row.extend(m.acceleration.iter().map(|&a| t.plain(a)));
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
pub fn joint_time_histories(model: &Model, results: &AnalysisResults, joints: Option<&[JointId]>, u: impl Into<TableFmt>) -> Table {
    let t: TableFmt = u.into();
    let u = &t.units;
    let (l, r) = (u.label(t.translation()), t.rotation_label());
    let mut headers = vec!["Output case".to_string(), "Time (s)".into(), "Joint".into()];
    headers.extend(["U1", "U2", "U3"].map(|h| format!("{h} ({l})")));
    headers.extend(["R1", "R2", "R3"].map(|h| format!("{h} ({r})")));
    let mut rows = NumRows::new(t);
    for (id, case) in model.cases.iter() {
        let Some(th) = results.time_history(id) else { continue };
        let chosen = match joints {
            Some(js) => js.to_vec(),
            None => default_history_joints(model, results, id),
        };
        let series: Vec<(&str, &Vec<[f64; 6]>)> =
            chosen.iter().filter_map(|j| th.joint_histories.get(j).map(|h| (model.joints.name_of(*j), h))).collect();
        for (n, &time) in th.times.iter().enumerate() {
            for (name, h) in &series {
                rows.push(u, vec![case.name.clone(), t.plain(time), name.to_string()], &h[n], &t.displacements());
            }
        }
    }
    Table { name: "Joint time histories", headers, rows: rows.finish() }
}

/// Section cut forces: one row per cut, output case and step (Max/Min for
/// envelopes), in each cut's axes about its reference point.
pub fn section_cut_forces(model: &Model, cuts: &[post::CutResult], u: impl Into<TableFmt>) -> Table {
    let t: TableFmt = u.into();
    let u = &t.units;
    let f = u.label(Quantity::Force);
    let m = u.label(Quantity::Moment);
    let mut headers = vec!["Cut".to_string(), "Output case".into(), "Step".into()];
    headers.extend(["F1", "F2", "F3"].map(|h| format!("{h} ({f})")));
    headers.extend(["M1", "M2", "M3"].map(|h| format!("{h} ({m})")));
    let mut rows = NumRows::new(t);
    for c in cuts {
        if let Err(e) = &c.geometry {
            rows.push(u, vec![c.name.clone(), String::new(), format!("not resolved: {e}")], &[], &[]);
            continue;
        }
        for ((src, forces), &envelope) in c.forces.iter().zip(&c.envelopes) {
            let name = model.source_name(*src).to_string();
            match forces {
                None => rows.push(u, vec![c.name.clone(), name, "not available".into()], &[], &[]),
                Some(fv) if envelope => {
                    rows.push(u, vec![c.name.clone(), name.clone(), "Max".into()], &fv.max, &FORCE_Q);
                    rows.push(u, vec![c.name.clone(), name, "Min".into()], &fv.min, &FORCE_Q);
                }
                Some(fv) => rows.push(u, vec![c.name.clone(), name, String::new()], &fv.max, &FORCE_Q),
            }
        }
    }
    Table { name: "Section cut forces", headers, rows: rows.finish() }
}

/// Unit labels and quantities of a result line quantity: (values, integral).
pub fn line_quantity_units(q: LineQuantity, u: &UnitSystem) -> ((String, Quantity), Option<(String, Quantity)>) {
    let moment_per_length = format!("{}-{}/{}", u.force.label(), u.length.label(), u.length.label());
    match q.kind() {
        LineQuantityKind::ForcePerLength => ((u.label(Quantity::ForcePerLength), Quantity::ForcePerLength), Some((u.label(Quantity::Force), Quantity::Force))),
        LineQuantityKind::MomentPerLength => ((moment_per_length, Quantity::Force), Some((u.label(Quantity::Moment), Quantity::Moment))),
        LineQuantityKind::Displacement => ((u.label(Quantity::Displacement), Quantity::Displacement), None),
    }
}

/// Result lines: per line, output case and step, the length over areas, the
/// integral of the line's quantity along it (forces and moments per unit
/// length; none for displacements), its mean (integral / length) and the
/// largest and smallest value.
pub fn result_line_values(model: &Model, lines: &[post::LineResult], u: impl Into<TableFmt>) -> Table {
    let t: TableFmt = u.into();
    let u = &t.units;
    let l = u.label(Quantity::Length);
    let headers = vec![
        "Line".to_string(),
        "Result".into(),
        "Output case".into(),
        "Step".into(),
        "Integral unit".into(),
        format!("Length over areas ({l})"),
        "Integral".into(),
        "Mean".into(),
        "Max".into(),
        "Min".into(),
    ];
    let mut rows = NumRows::new(t);
    for line in lines {
        let ((vu, vq), int) = line_quantity_units(line.quantity, u);
        let result = format!("{} ({vu})", line.quantity.label());
        let g = match &line.geometry {
            Ok(g) => g,
            Err(e) => {
                rows.push(u, vec![line.name.clone(), result, String::new(), format!("not resolved: {e}"), String::new()], &[], &[]);
                continue;
            }
        };
        for d in &line.diagrams {
            let name = model.source_name(d.source).to_string();
            let mean = d.integral.map(|v| v / g.covered);
            let integral = if int.is_some() { d.integral } else { None };
            let values = [g.covered, integral.unwrap_or(f64::NAN), mean.unwrap_or(f64::NAN), d.max, d.min];
            let iq = int.as_ref().map_or(Quantity::Force, |i| i.1);
            let iu = int.as_ref().map_or(String::new(), |i| i.0.clone());
            rows.push(u, vec![line.name.clone(), result.clone(), name, d.step.to_string(), iu], &values, &[Quantity::Length, iq, vq, vq, vq]);
        }
    }
    let mut table = Table { name: "Result lines", headers, rows: rows.finish() };
    blank_missing(&mut table);
    table
}

/// Storey shears, overturning moments, drifts (max on the column lines and
/// at the centre of mass), the centre of mass's displacement and the storey
/// stiffness per storey and output case (top storey first, as storey tables
/// are read).
pub fn storey_forces(model: &Model, sr: &post::StoreyResults, u: impl Into<TableFmt>) -> Table {
    let t: TableFmt = u.into();
    let u = &t.units;
    let (f, m, l, k) = (u.label(Quantity::Force), u.label(Quantity::Moment), u.label(Quantity::Length), u.label(Quantity::TranslationalStiffness));
    let mut headers = vec!["Storey".to_string(), format!("Elevation ({l})"), "Output case".into(), "Step".into()];
    headers.extend([format!("VX ({f})"), format!("VY ({f})"), format!("P ({f})"), format!("MX ({m})"), format!("MY ({m})"), format!("MZ ({m})")]);
    let dl = u.label(t.translation());
    headers.extend([format!("Drift X ({dl})"), format!("Drift Y ({dl})"), "Drift ratio X".into(), "Drift ratio Y".into(), "Max/avg X".into(), "Max/avg Y".into()]);
    headers.extend([format!("KX ({k})"), format!("KY ({k})")]);
    headers.extend([
        format!("UX at CM ({dl})"),
        format!("UY at CM ({dl})"),
        format!("Drift X at CM ({dl})"),
        format!("Drift Y at CM ({dl})"),
        "Drift ratio X at CM".into(),
        "Drift ratio Y at CM".into(),
    ]);
    let q = [
        Quantity::Force,
        Quantity::Force,
        Quantity::Force,
        Quantity::Moment,
        Quantity::Moment,
        Quantity::Moment,
        t.translation(),
        t.translation(),
        Quantity::Dimensionless,
        Quantity::Dimensionless,
        Quantity::Dimensionless,
        Quantity::Dimensionless,
        Quantity::TranslationalStiffness,
        Quantity::TranslationalStiffness,
        t.translation(),
        t.translation(),
        t.translation(),
        t.translation(),
        Quantity::Dimensionless,
        Quantity::Dimensionless,
    ];
    let mut rows = NumRows::new(t);
    let n = |v: Option<f64>| v.unwrap_or(f64::NAN);
    let mut order: Vec<(ResultSource, &'static str)> = Vec::new();
    for r in &sr.rows {
        if !order.contains(&(r.source, r.step)) {
            order.push((r.source, r.step));
        }
    }
    for (src, step) in order {
        for row in sr.rows.iter().filter(|r| r.source == src && r.step == step).rev() {
            let st = &sr.storeys[row.storey];
            let d = |k: usize| row.drift[k];
            let values = [
                n(row.shear.map(|v| v[0])),
                n(row.shear.map(|v| v[1])),
                n(row.axial),
                n(row.overturning.map(|v| v[0])),
                n(row.overturning.map(|v| v[1])),
                n(row.torsion),
                n(d(0).map(|x| x.max)),
                n(d(1).map(|x| x.max)),
                n(d(0).map(|x| x.ratio)),
                n(d(1).map(|x| x.ratio)),
                n(d(0).map(|x| x.max_over_avg)),
                n(d(1).map(|x| x.max_over_avg)),
                n(row.stiffness[0]),
                n(row.stiffness[1]),
                n(row.cm_displacement.map(|v| v[0])),
                n(row.cm_displacement.map(|v| v[1])),
                n(row.cm_drift.map(|v| v[0])),
                n(row.cm_drift.map(|v| v[1])),
                n(row.cm_drift_ratio(st.height).map(|v| v[0])),
                n(row.cm_drift_ratio(st.height).map(|v| v[1])),
            ];
            let prefix = vec![st.name.clone(), t.si(Quantity::Length, st.elevation), model.source_name(src).to_string(), step.to_string()];
            rows.push(u, prefix, &values, &q);
        }
    }
    let mut table = Table { name: "Storey results", headers, rows: rows.finish() };
    blank_missing(&mut table);
    table
}

/// Storey heights, masses, centres of mass and of rigidity, how the centre
/// of rigidity was found and how the floor is read at the centre of mass
/// (top storey first).
pub fn storey_properties(model: &Model, sr: &post::StoreyResults, u: impl Into<TableFmt>) -> Table {
    let t: TableFmt = u.into();
    let u = &t.units;
    let (l, ms) = (u.label(Quantity::Length), u.label(Quantity::Mass));
    let headers = vec![
        "Storey".to_string(),
        format!("Elevation ({l})"),
        format!("Height ({l})"),
        "Diaphragm".into(),
        format!("Mass X ({ms})"),
        format!("Mass Y ({ms})"),
        format!("XCM ({l})"),
        format!("YCM ({l})"),
        format!("XCR ({l})"),
        format!("YCR ({l})"),
        "Column lines".into(),
        "CR from".into(),
        "Floor at CM".into(),
    ];
    let q = [Quantity::Length, Quantity::Mass, Quantity::Mass, Quantity::Length, Quantity::Length, Quantity::Length, Quantity::Length];
    let mut rows = NumRows::new(t);
    for st in sr.storeys.iter().rev() {
        let d = st.diaphragm.map_or_else(String::new, |d| model.diaphragms.name_of(d).to_string());
        let cm = st.centre_of_mass.unwrap_or([f64::NAN; 2]);
        let cr = st.centre_of_rigidity.unwrap_or([f64::NAN; 2]);
        let values = [st.height, st.mass[0], st.mass[1], cm[0], cm[1], cr[0], cr[1]];
        rows.push(u, vec![st.name.clone(), t.si(Quantity::Length, st.elevation)], &values, &q);
        let row = rows.rows.last_mut().expect("row just pushed");
        row.0.push(d);
        row.0.push(st.lines.to_string());
        row.0.push(
            match st.rigidity_basis {
                Some(keystone_solver::RigidityBasis::Diaphragm) => "Rigid diaphragm",
                Some(keystone_solver::RigidityBasis::FloorMadeRigid) => "Floor made rigid",
                None => "",
            }
            .into(),
        );
        row.0.push(
            match st.drift_point.map(|p| p.1) {
                Some(post::FloorKind::RigidDiaphragm) => "Rigid motion",
                Some(post::FloorKind::MassWeightedMean) => "Mass-weighted mean",
                None => "",
            }
            .into(),
        );
    }
    let mut table = Table { name: "Storey mass and rigidity", headers, rows: rows.finish() };
    // The diaphragm and line columns were kept with the text cells: move them into place.
    for r in &mut table.rows {
        let floor = r.remove(5);
        let basis = r.remove(4);
        let lines = r.remove(3);
        let diaphragm = r.remove(2);
        r.insert(3, diaphragm);
        r.push(lines);
        r.push(basis);
        r.push(floor);
    }
    blank_missing(&mut table);
    table
}

/// Cells of values that do not exist (NaN) are shown empty.
fn blank_missing(t: &mut Table) {
    for r in &mut t.rows {
        for c in r.iter_mut() {
            if c == "NaN" {
                c.clear();
            }
        }
    }
}

pub fn all_tables(model: &Model, results: &AnalysisResults, u: &UnitSystem) -> Vec<Table> {
    all_tables_in(model, results, u.into())
}

/// [`all_tables`] in a [`TableFmt`] (the results tables window shows them
/// in [`Style::Display`]; CSV export uses [`Style::Export`]).
pub fn all_tables_in(model: &Model, results: &AnalysisResults, t: TableFmt) -> Vec<Table> {
    let u = t;
    let sources = static_sources(model, results);
    let mut post_tables = Vec::new();
    if !model.section_cuts.is_empty() {
        post_tables.push(section_cut_forces(model, &post::section_cut_results(model, results), u));
    }
    if !model.result_lines.is_empty() {
        post_tables.push(result_line_values(model, &post::result_line_results(model, results), u));
    }
    if !model.storeys.is_empty() {
        let rigidity = keystone_solver::storey_centres_of_rigidity(model).ok();
        let sr = post::storey_results(model, results, rigidity.as_deref());
        post_tables.push(storey_forces(model, &sr, u));
        post_tables.push(storey_properties(model, &sr, u));
    }
    let mut out = vec![
        joint_displacements(model, results, &sources, u),
        joint_reactions(model, results, &sources, u),
        base_reactions(results, &sources, u),
        frame_forces(model, results, &sources, u),
        area_forces(model, results, &sources, u),
        modal_periods_in(model, results, t.style),
        modal_participation_in(model, results, t.style),
        spectrum_modes_in(model, results, t.style),
        joint_time_histories(model, results, None, u),
    ];
    if !model.constraints.is_empty() {
        out.insert(3, joint_constraint_forces(model, results, &sources, u));
    }
    // Spring forces after the area forces, when the model has springs.
    let line = model.frames.values().any(|f| f.line_spring.is_some_and(|s| !s.is_zero()));
    let area = model.areas.values().any(|a| a.springs.is_some_and(|s| !s.is_zero()));
    if line || area {
        let at = out.iter().position(|t| t.name == "Area forces").map_or(out.len(), |k| k + 1);
        let mut springs = Vec::new();
        if line {
            springs.push(line_spring_forces(model, results, &sources, u));
        }
        if area {
            springs.push(area_spring_forces(model, results, &sources, u));
        }
        springs.push(spring_resultants(model, results, &sources, u));
        out.splice(at..at, springs);
    }
    out.extend(post_tables);
    out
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
    fn noise_is_shown_as_zero() {
        // Relative to the largest value of the same quantity.
        assert_eq!(fmt_result(2.9e-7, 1.0e3, Quantity::Length), "0");
        assert_eq!(fmt_result(-2.9e-7, 1.0e3, Quantity::Length), "0");
        assert!(fmt_result(2.9e-7, 1.0, Quantity::Length).contains('e'));
        // Absolute floor for forces in display units.
        assert_eq!(fmt_result(-4.0e-7, 1.0, Quantity::Force), "0");
        assert_eq!(fmt_result(-0.0, 0.0, Quantity::Moment), "0");
        assert_eq!(fmt_result(-12.5, 100.0, Quantity::Moment), "-12.5");
    }

    #[test]
    fn reaction_table_has_no_noise() {
        let m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
        let r = analyze(&m).unwrap();
        let t = joint_reactions(&m, &r, &static_sources(&m, &r), &UnitSystem::KN_M_C);
        assert!(!t.rows.is_empty());
        for row in &t.rows {
            for cell in &row[3..] {
                assert_ne!(cell, "-0");
                let v: f64 = cell.parse().unwrap();
                assert!(v == 0.0 || v.abs() >= 1e-6, "noise {cell}");
            }
        }
    }

    /// Reactions in joint local axes: a beam on a pin and a roller whose
    /// rolling plane is tilted 30° (B = 30°, restrained along local 3) under
    /// a uniform load. Globally the roller reaction is R·(−sin 30°, 0, cos 30°)
    /// with R = V/cos 30°; in its local axes it is (0, 0, R): the hand
    /// rotation F_local = R·F of the global values. The default table stays global.
    #[test]
    fn joint_reactions_in_joint_local_axes() {
        let mut m = templates::continuous_beam(&[6.0]);
        let ids: Vec<JointId> = m.joints.ids().collect();
        let roller = ids[1];
        m.joints[roller].restraint = [false, false, true, false, false, false];
        m.joints[roller].local_axes = Some([0.0, 30.0, 0.0]);
        let r = analyze(&m).unwrap();
        let sources = static_sources(&m, &r);
        let global = joint_reactions(&m, &r, &sources, &UnitSystem::KN_M_C);
        let local = joint_reactions_in(&m, &r, &sources, &UnitSystem::KN_M_C, true);
        assert_eq!(global.name, "Joint reactions");
        assert_eq!(local.name, "Joint reactions (joint local axes)");
        assert_eq!(global.headers, local.headers);
        let (sn, cs) = 30f64.to_radians().sin_cos();
        let name = m.joints[roller].name.clone();
        let pin = m.joints[ids[0]].name.clone();
        let mut checked = 0;
        for (g, l) in global.rows.iter().zip(&local.rows) {
            let num = |row: &Vec<String>, k: usize| row[3 + k].parse::<f64>().unwrap();
            if g[0] == pin {
                assert_eq!(g, l, "a joint without local axes is the same in both");
                continue;
            }
            assert_eq!(g[0], name);
            // Global: the reaction lies along local 3 = (−sin 30°, 0, cos 30°).
            let (fx, fz) = (num(g, 0), num(g, 2));
            let size = fz / cs;
            assert!((fx + size * sn).abs() < 1e-3 * size.abs(), "{g:?}");
            // Local: the hand rotation of the global values (1e-6 of R: table rounding).
            let rot = m.joints[roller].rotation().unwrap();
            let gv = [num(g, 0), num(g, 1), num(g, 2)];
            for k in 0..3 {
                let hand = rot[k][0] * gv[0] + rot[k][1] * gv[1] + rot[k][2] * gv[2];
                assert!((num(l, k) - hand).abs() <= 1e-3 * size.abs().max(1.0), "F{} {} vs {hand}", k + 1, num(l, k));
            }
            assert!(num(l, 0).abs() < 1e-3 * size.abs() && num(l, 1).abs() < 1e-9, "no reaction along the rolling plane: {l:?}");
            assert!((num(l, 2) - size).abs() < 1e-3 * size.abs(), "F3 = R: {l:?}");
            checked += 1;
        }
        assert!(checked >= 2, "dead and live");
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
        let case = m.cases.insert(LoadCase::new("TH", LoadCaseKind::LinearTimeHistory {
            method: TimeHistoryMethod::ModalSuperposition { modal_case: modal, damping: 0.05 },
            loads: vec![TimeHistoryLoad { source: TimeHistorySource::GroundAcceleration { direction: 0 }, function: f, scale: 0.3 }],
            steps: 50,
            dt: 0.01,
        }));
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

#[cfg(test)]
mod post_tests {
    use super::*;

    #[test]
    fn section_cut_and_storey_tables() {
        let mut m = templates::space_frame(2, 6.0, 1, 5.0, 2, 3.5);
        let r = analyze(&m).unwrap();
        let plain = all_tables(&m, &r, &UnitSystem::KN_M_C);
        assert!(plain.iter().all(|t| t.name != "Storey results" && t.name != "Section cut forces"));
        let g = keystone_core::model::storeys::generate(&m, &StoreySource::GridZ, None).unwrap();
        m.set_storeys(g.storeys);
        m.section_cuts.insert(SectionCut::horizontal("Base", 0.0));
        let r = analyze(&m).unwrap();
        let tables = all_tables(&m, &r, &UnitSystem::KN_M_C);
        let sources: usize = static_sources(&m, &r).iter().map(|(s, _)| if r.is_envelope(*s) { 2 } else { 1 }).sum();
        let cut = tables.iter().find(|t| t.name == "Section cut forces").unwrap();
        assert_eq!(cut.rows.len(), sources);
        assert!(cut.to_csv().starts_with("Cut,Output case,Step,F1 (kN)"));
        let st = tables.iter().find(|t| t.name == "Storey results").unwrap();
        assert_eq!(st.rows.len(), 2 * sources);
        assert_eq!(st.rows[0][0], "Storey 2", "top storey first");
        let props = tables.iter().find(|t| t.name == "Storey mass and rigidity").unwrap();
        assert_eq!(props.headers[3], "Diaphragm");
        assert_eq!(props.rows.len(), 2);
        assert_eq!(props.rows[1][2], "3.5");
        assert_eq!(props.rows[1][10], "6", "six column lines");
        assert_eq!(&props.headers[11..], ["CR from", "Floor at CM"]);
        assert_eq!(props.rows[1][11], "Floor made rigid", "no diaphragm: the floor made rigid for the centre of rigidity");
        assert_eq!(props.rows[1][12], "Mass-weighted mean");
        assert!(st.headers.iter().any(|h| h == "Drift X at CM (m)"));
    }

    #[test]
    fn result_line_table() {
        let mut m = templates::space_frame(1, 6.0, 1, 5.0, 1, 3.5);
        let mat = m.materials.first_id().unwrap();
        let sec = m.shell_sections.insert(ShellSection::new("SLAB", mat, ShellKind::Shell, 0.2));
        let top: Vec<JointId> = m.joints.iter().filter(|(_, j)| j.position[2] > 1.0).map(|(id, _)| id).collect();
        let mut corners: Vec<JointId> = top.clone();
        corners.sort_by(|&a, &b| {
            let (pa, pb) = (m.joints[a].position, m.joints[b].position);
            pa[1].total_cmp(&pb[1]).then(if pa[1] < 1.0 { pa[0].total_cmp(&pb[0]) } else { pb[0].total_cmp(&pa[0]) })
        });
        m.add_area(corners, sec);
        let mut line = ResultLine::new("RL1", [0.0, 2.5, 3.5], [6.0, 2.5, 3.5], ProjectionAxis::Z);
        line.quantity = LineQuantity::Mn;
        m.result_lines.insert(line.clone());
        line.name = "RL2".into();
        line.quantity = LineQuantity::Uz;
        m.result_lines.insert(line);
        let r = analyze(&m).unwrap();
        let tables = all_tables(&m, &r, &UnitSystem::KN_M_C);
        let t = tables.iter().find(|t| t.name == "Result lines").unwrap();
        assert!(t.to_csv().starts_with("Line,Result,Output case,Step,Integral unit,Length over areas (m),Integral,Mean,Max,Min"));
        let sources: usize = static_sources(&m, &r).iter().map(|(s, _)| if r.is_envelope(*s) { 2 } else { 1 }).sum();
        assert_eq!(t.rows.len(), 2 * sources);
        assert_eq!(t.rows[0][1], "Mn (kN-m/m)");
        assert_eq!(t.rows[0][4], "kN-m");
        assert_eq!(t.rows[0][5], "6");
        let disp = t.rows.iter().find(|r| r[0] == "RL2").unwrap();
        assert_eq!(disp[4], "", "no integral of a displacement");
        assert_eq!(disp[6], "");
    }
}
