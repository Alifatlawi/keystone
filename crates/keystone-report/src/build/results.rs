//! Result chapters: the summary per case and combination, reactions with
//! the Σ loads = Σ reactions check, displacements and member forces as
//! extremes (with the object and the case where they occur) and, when
//! chosen, the full tables of the app in its number style; modal results.

use super::{Ctx, GroupFilter};
use crate::doc::{Chapter, RowStyle, Table};
use keystone_core::{ChapterSettings, Quantity, ResultSource};
use keystone_io::tables::results::{self as io, TableFmt};
use keystone_session::review::balance::{BalanceStatus, load_balance};
use keystone_solver::{AnalysisResults, StaticResult};

/// Largest number of rows a full table prints (the rest is left out with a note).
const MAX_ROWS: usize = 20_000;

fn no_results(c: &mut Chapter) {
    c.note("No analysis results: run the analysis before printing the report to include this chapter's results.");
}

/// The static cases and combinations of the chapter, in results order.
fn sources(ctx: &Ctx, results: &AnalysisResults, ch: &ChapterSettings, c: &mut Chapter) -> Vec<(ResultSource, String)> {
    let all = io::static_sources(ctx.model, results);
    match &ch.sources {
        Some(chosen) => {
            let picked: Vec<_> = all.into_iter().filter(|(s, _)| chosen.contains(s)).collect();
            let names: Vec<&str> = picked.iter().map(|(_, n)| n.as_str()).collect();
            c.note(if names.is_empty() { "No load case or combination with results is chosen for this chapter.".to_string() } else { format!("Load cases and combinations: {}.", names.join(", ")) });
            picked
        }
        None => all,
    }
}

/// The result sides of a source: one for a static case, max and min for envelopes.
fn sides(results: &AnalysisResults, src: ResultSource) -> Vec<&StaticResult> {
    match results.envelope(src) {
        Some((max, min)) if results.is_envelope(src) => vec![max, min],
        Some((r, _)) => vec![r],
        None => Vec::new(),
    }
}

/// Largest and smallest value of each of six components with where and in
/// which case they occur.
struct Extremes {
    max: [Option<(f64, String, String)>; 6],
    min: [Option<(f64, String, String)>; 6],
}

impl Extremes {
    fn new() -> Self {
        Self { max: Default::default(), min: Default::default() }
    }

    fn add(&mut self, values: &[f64; 6], object: impl Fn() -> String, source: &str) {
        for k in 0..6 {
            let v = values[k];
            if !v.is_finite() {
                continue;
            }
            if self.max[k].as_ref().is_none_or(|m| v > m.0) {
                self.max[k] = Some((v, object(), source.to_string()));
            }
            if self.min[k].as_ref().is_none_or(|m| v < m.0) {
                self.min[k] = Some((v, object(), source.to_string()));
            }
        }
    }

    fn table(&self, ctx: &Ctx, caption: &str, names: [&str; 6], q: [Quantity; 6], object: &str) -> Table {
        let mut t = Table::new(
            caption,
            vec!["Value".into(), "Unit".into(), "Max".into(), object.into(), "Case / combination".into(), "Min".into(), object.into(), "Case / combination".into()],
        );
        for k in 0..6 {
            let (Some(mx), Some(mn)) = (&self.max[k], &self.min[k]) else { continue };
            // Components that are zero everywhere (out of the plane of a plane frame) are left out.
            if mx.0 == 0.0 && mn.0 == 0.0 {
                continue;
            }
            t.row(vec![
                names[k].to_string(),
                ctx.unit(q[k]),
                ctx.fmt(q[k], clean(mx.0, mx.0.abs().max(mn.0.abs()))),
                mx.1.clone(),
                mx.2.clone(),
                ctx.fmt(q[k], clean(mn.0, mx.0.abs().max(mn.0.abs()))),
                mn.1.clone(),
                mn.2.clone(),
            ]);
        }
        t
    }
}

/// Round-off against the peak of the component set to zero (as the app's tables).
fn clean(v: f64, peak: f64) -> f64 {
    if v.abs() < io::NOISE_REL * peak { 0.0 } else { v }
}

const FORCES: [Quantity; 6] = [Quantity::Force, Quantity::Force, Quantity::Force, Quantity::Moment, Quantity::Moment, Quantity::Moment];
const DISPLACEMENTS: [Quantity; 6] =
    [Quantity::Displacement, Quantity::Displacement, Quantity::Displacement, Quantity::Rotation, Quantity::Rotation, Quantity::Rotation];

/// Analysis statistics, warnings and one row per case and combination.
pub(crate) fn summary(ctx: &Ctx, ch: &ChapterSettings, c: &mut Chapter) {
    let Some(results) = ctx.results else { return no_results(c) };
    let s = &results.stats;
    let mut rows = vec![
        ("Joints".to_string(), s.joints.to_string()),
        (ctx.naming.object("Frames").to_string(), s.frames.to_string()),
    ];
    if s.areas > 0 {
        rows.push((ctx.naming.object("Areas").to_string(), s.areas.to_string()));
    }
    rows.push(("Equations".to_string(), s.equations.to_string()));
    c.key_values(rows);
    if !results.warnings.is_empty() {
        c.heading("Analysis messages");
        for w in &results.warnings {
            c.paragraph(w.lines().join(" "));
        }
    }
    let srcs = sources(ctx, results, ch, c);
    let forces = ctx.naming.forces();
    let (d, f, m) = (ctx.unit(Quantity::Displacement), ctx.unit(Quantity::Force), ctx.unit(Quantity::Moment));
    let mut t = Table::new(
        "Extremes per load case and combination",
        vec![
            "Case / combination".into(),
            format!("Max |u| ({d})"),
            "at joint".into(),
            format!("Max |{}| ({f})", forces[0]),
            format!("Max |V| ({f})"),
            format!("Max |M| ({m})"),
            format!("at {}", ctx.naming.object("Frame").to_lowercase()),
            format!("Σ reactions {} ({f})", reaction_name(ctx.naming.global_dofs()[2])),
        ],
    );
    for (src, name) in &srcs {
        let mut u_max = (0.0f64, String::new());
        let (mut n_max, mut v_max, mut m_max, mut m_at) = (0.0f64, 0.0f64, 0.0f64, String::new());
        let mut fz = f64::NAN;
        for r in sides(results, *src) {
            for (j, v) in &r.displacements {
                let u = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                if u > u_max.0 {
                    u_max = (u, ctx.model.joints.name_of(*j).to_string());
                }
            }
            for (fid, fr) in &r.frames {
                for f in &fr.forces {
                    n_max = n_max.max(f[0].abs());
                    v_max = v_max.max(f[1].abs()).max(f[2].abs());
                    let mm = f[4].abs().max(f[5].abs());
                    if mm > m_max {
                        m_max = mm;
                        m_at = ctx.model.frames.name_of(*fid).to_string();
                    }
                }
            }
            if fz.is_nan() {
                fz = r.base_reaction[2];
            }
        }
        let envelope = results.is_envelope(*src);
        t.row(vec![
            name.clone(),
            ctx.fmt(Quantity::Displacement, u_max.0),
            u_max.1,
            ctx.fmt(Quantity::Force, n_max),
            ctx.fmt(Quantity::Force, v_max),
            ctx.fmt(Quantity::Moment, m_max),
            m_at,
            if envelope || fz.is_nan() { "-".into() } else { ctx.fmt(Quantity::Force, fz) },
        ]);
    }
    c.table(t);
    c.note("|u| is the resultant translation of a joint; |V| and |M| are the larger of the two shear forces and bending moments of a member. Envelopes (combinations of the envelope type, spectrum cases) take both sides.");
}

/// Σ loads = Σ reactions per case, extremes of the reactions, and the full
/// reactions table when chosen.
pub(crate) fn reactions(ctx: &Ctx, ch: &ChapterSettings, c: &mut Chapter) {
    let Some(results) = ctx.results else { return no_results(c) };
    let srcs = sources(ctx, results, ch, c);
    let filter = ctx.group_filter(ch, c);
    let dofs = ctx.naming.global_dofs();
    let fnames: [String; 6] = std::array::from_fn(|k| reaction_name(dofs[k]));
    let f = ctx.unit(Quantity::Force);

    c.heading("Equilibrium: Σ loads = Σ reactions");
    let mut t = Table::new(
        "Sum of applied loads and sum of reactions",
        vec![
            "Case / combination".into(),
            format!("Loads Σ{} ({f})", fnames[0]),
            format!("Loads Σ{} ({f})", fnames[1]),
            format!("Loads Σ{} ({f})", fnames[2]),
            format!("Reactions Σ{} ({f})", fnames[0]),
            format!("Reactions Σ{} ({f})", fnames[1]),
            format!("Reactions Σ{} ({f})", fnames[2]),
            "Difference".into(),
            "Status".into(),
        ],
    );
    let chosen: Vec<ResultSource> = srcs.iter().map(|s| s.0).collect();
    for b in load_balance(ctx.model, results).into_iter().filter(|b| chosen.contains(&b.source)) {
        let fmt = |v: f64| ctx.fmt(Quantity::Force, v);
        let loads = b.loads.map_or(["-".to_string(), "-".into(), "-".into()], |l| [fmt(l[0]), fmt(l[1]), fmt(l[2])]);
        let (status, style) = match b.status {
            BalanceStatus::Balanced => ("balanced", RowStyle::Normal),
            BalanceStatus::Unbalanced => ("NOT balanced", RowStyle::Warning),
            BalanceStatus::NotApplicable => ("n/a", RowStyle::Normal),
        };
        t.styled_row(
            vec![
                b.name.clone(),
                loads[0].clone(),
                loads[1].clone(),
                loads[2].clone(),
                fmt(b.reactions[0]),
                fmt(b.reactions[1]),
                fmt(b.reactions[2]),
                b.difference.map_or("-".into(), |d| format!("{} %", keystone_core::units::fmt_fixed(100.0 * d, 3))),
                status.into(),
            ],
            style,
        );
    }
    c.table(t);
    c.note("Applied loads are summed independently from the load definitions; reactions act on the structure, so a balanced case has reactions equal and opposite to the loads. The difference is relative to the largest load; cases within 0.1 % are balanced. Envelopes, spectrum and P-Delta cases are not compared (n/a).");

    c.heading("Extreme reactions");
    let mut ex = Extremes::new();
    for (src, name) in &srcs {
        for r in sides(results, *src) {
            for (j, v) in &r.reactions {
                if filter.as_ref().is_some_and(|g| !g.joint_ids.contains(j)) {
                    continue;
                }
                ex.add(v, || ctx.model.joints.name_of(*j).to_string(), name);
            }
        }
    }
    let names: [&str; 6] = std::array::from_fn(|k| fnames[k].as_str());
    c.table(ex.table(ctx, "Largest and smallest support reactions", names, FORCES, ctx.naming.object("Joint")));
    if ch.full_tables {
        full_table(ctx, c, "Support reactions, all supports", io::joint_reactions(ctx.model, results, &srcs, TableFmt::display(&ctx.units)), filter.as_ref(), true);
    }
}

/// The reaction name of a degree of freedom: UX → FX, RX → MX (uX → FX in EN naming).
fn reaction_name(dof: &str) -> String {
    let axis = dof.chars().last().unwrap_or('X').to_ascii_uppercase();
    if dof.starts_with(['R', 'φ']) { format!("M{axis}") } else { format!("F{axis}") }
}

pub(crate) fn displacements(ctx: &Ctx, ch: &ChapterSettings, c: &mut Chapter) {
    let Some(results) = ctx.results else { return no_results(c) };
    let srcs = sources(ctx, results, ch, c);
    let filter = ctx.group_filter(ch, c);
    let mut ex = Extremes::new();
    for (src, name) in &srcs {
        for r in sides(results, *src) {
            for (j, v) in &r.displacements {
                if filter.as_ref().is_some_and(|g| !g.joint_ids.contains(j)) {
                    continue;
                }
                ex.add(v, || ctx.model.joints.name_of(*j).to_string(), name);
            }
        }
    }
    c.table(ex.table(ctx, "Largest and smallest joint displacements", ctx.naming.global_dofs(), DISPLACEMENTS, ctx.naming.object("Joint")));
    c.note("Displacements in global axes; rotations about the global axes.");
    if ch.full_tables {
        full_table(ctx, c, "Joint displacements, all joints", io::joint_displacements(ctx.model, results, &srcs, TableFmt::display(&ctx.units)), filter.as_ref(), true);
    }
}

pub(crate) fn member_forces(ctx: &Ctx, ch: &ChapterSettings, c: &mut Chapter) {
    let Some(results) = ctx.results else { return no_results(c) };
    let srcs = sources(ctx, results, ch, c);
    let filter = ctx.group_filter(ch, c);
    let mut ex = Extremes::new();
    for (src, name) in &srcs {
        for r in sides(results, *src) {
            for (fid, fr) in &r.frames {
                if filter.as_ref().is_some_and(|g| !g.frame_ids.contains(fid)) {
                    continue;
                }
                for (x, f) in fr.stations.iter().zip(&fr.forces) {
                    let object = || format!("{} at {} {}", ctx.model.frames.name_of(*fid), ctx.fmt(Quantity::Length, *x), ctx.unit(Quantity::Length));
                    ex.add(f, object, name);
                }
            }
        }
    }
    let member = ctx.naming.object("Frame");
    c.table(ex.table(ctx, "Largest and smallest member forces", ctx.naming.forces(), FORCES, member));
    c.note(format!(
        "Member forces in the member's local axes at the output stations; the position is measured from the {} end i.",
        member.to_lowercase()
    ));
    if ch.full_tables {
        full_table(ctx, c, "Member forces at the output stations", io::frame_forces(ctx.model, results, &srcs, TableFmt::display(&ctx.units)), filter.as_ref(), false);
    }
}

/// Modal periods and mass participation; false when no modal case has results.
pub(crate) fn modal(ctx: &Ctx, c: &mut Chapter) -> bool {
    let Some(results) = ctx.results else { return false };
    let periods = io::modal_periods_in(ctx.model, results, io::Style::Display);
    if periods.rows.is_empty() {
        return false;
    }
    c.table(from_io(ctx, periods, "Modal periods and frequencies"));
    let part = io::modal_participation_in(ctx.model, results, io::Style::Display);
    if !part.rows.is_empty() {
        c.table(from_io(ctx, part, "Modal mass participation ratios"));
    }
    let spectrum = io::spectrum_modes_in(ctx.model, results, io::Style::Display);
    if !spectrum.rows.is_empty() {
        c.table(from_io(ctx, spectrum, "Response spectrum modal responses"));
    }
    true
}

/// An app table as a report table, with the headers in the project's naming.
fn from_io(ctx: &Ctx, t: io::Table, caption: &str) -> Table {
    let mut out = Table::new(caption, t.headers.iter().map(|h| super::pretty_unit(&rename_header(ctx, h))).collect());
    out.rows = t.rows;
    out
}

/// "V2 (kN)" → "Vz (kN)" in the EN naming; other headers unchanged.
fn rename_header(ctx: &Ctx, h: &str) -> String {
    let (name, rest) = h.split_once(' ').map_or((h, ""), |(n, r)| (n, r));
    match keystone_core::model::terms::TERMS.iter().find(|t| t.sap == name) {
        Some(t) => {
            let n = match ctx.naming {
                keystone_core::AxisNaming::Sap => t.sap,
                keystone_core::AxisNaming::Eurocode => t.en,
            };
            if rest.is_empty() { n.to_string() } else { format!("{n} {rest}") }
        }
        None => h.to_string(),
    }
}

/// A full app table limited to the chapter's group (by the object name in
/// the first column) and to [`MAX_ROWS`] rows.
fn full_table(ctx: &Ctx, c: &mut Chapter, caption: &str, t: io::Table, filter: Option<&GroupFilter>, joints: bool) {
    let mut out = from_io(ctx, t, caption);
    if let Some(g) = filter {
        let names = if joints { &g.joints } else { &g.frames };
        out.rows.retain(|r| r.first().is_some_and(|n| names.contains(n)));
    }
    let total = out.rows.len();
    if total > MAX_ROWS {
        out.rows.truncate(MAX_ROWS);
        c.note(format!("The table has {total} rows; the first {MAX_ROWS} are printed. Limit the chapter to a group or to fewer cases to print the rest."));
    }
    c.table(out);
}
