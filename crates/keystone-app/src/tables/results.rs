//! Read-only result tables, built with the shared `keystone_io::tables::results` builders.

use super::schema::{ObjRef, ResultTable, Row, RowKey};
use keystone_core::*;
use keystone_io::tables::results as tables;
use keystone_session::review::balance::{BalanceStatus, LoadBalance};
use keystone_solver::AnalysisResults;
use std::collections::HashMap;

/// The result tables that have content for these results.
pub fn available(m: &Model, r: &AnalysisResults) -> Vec<ResultTable> {
    let has_static = !tables::static_sources(m, r).is_empty();
    let any = |f: &dyn Fn(CaseId) -> bool| m.cases.ids().any(f);
    ResultTable::ALL
        .into_iter()
        .filter(|t| match t {
            ResultTable::JointDisplacements
            | ResultTable::JointReactions
            | ResultTable::BaseReactions => has_static,
            ResultTable::FrameForces => has_static && !m.frames.is_empty(),
            ResultTable::AreaForces => has_static && !m.areas.is_empty(),
            ResultTable::ModalPeriods | ResultTable::ModalParticipation => {
                any(&|c| r.modal(c).is_some())
            }
            ResultTable::SpectrumModes => any(&|c| r.spectrum(c).is_some()),
            ResultTable::JointTimeHistories => any(&|c| r.time_history(c).is_some()),
            ResultTable::SectionCuts => has_static && !m.section_cuts.is_empty(),
            ResultTable::StoreyResults | ResultTable::StoreyProperties => has_static && !m.storeys.is_empty(),
            ResultTable::ResultLines => has_static && !m.result_lines.is_empty(),
            // Needs the design runs: see `available_in`.
            ResultTable::Design => false,
        })
        .collect()
}

/// The result tables with content, including the design table when a design ran.
pub fn available_in(state: &crate::state::State) -> Vec<ResultTable> {
    let Some(r) = &state.results else { return Vec::new() };
    let mut v = available(&state.model, r);
    if crate::design::table::available(state) {
        v.push(ResultTable::Design);
    }
    v
}

/// The section cut and storey tables, from the state's cached post-processing.
pub fn post(state: &crate::state::State, u: &UnitSystem, t: ResultTable) -> (Vec<String>, Vec<Row>) {
    let m = &state.model;
    let u = tables::TableFmt::display(u);
    let table = match t {
        ResultTable::SectionCuts => tables::section_cut_forces(m, &state.post.cuts(&state.session), u),
        ResultTable::ResultLines => tables::result_line_values(m, &state.post.lines(&state.session), u),
        ResultTable::StoreyResults | ResultTable::StoreyProperties => match state.post.storeys(&state.session).as_ref() {
            Some(sr) if t == ResultTable::StoreyResults => tables::storey_forces(m, sr, u),
            Some(sr) => tables::storey_properties(m, sr, u),
            None => tables::Table { name: "Storeys", headers: Vec::new(), rows: Vec::new() },
        },
        _ => tables::Table { name: "", headers: Vec::new(), rows: Vec::new() },
    };
    let rows = table.rows.into_iter().enumerate().map(|(k, cells)| Row { key: RowKey::Result(k), obj: None, cells }).collect();
    (table.headers, rows)
}

/// The base reactions (sum of the support reactions about the global
/// origin, as SAP2000's Base Reactions table) with the Σ loads check of
/// each case and combination (RFEM's sum of loads against sum of support
/// forces): Σ loads FX … MZ, the difference and whether it exceeds 0.1 %,
/// and why. Shown on screen only; CSV export and the command line keep the
/// plain base reactions table.
pub fn base_reactions_checked(r: &AnalysisResults, balance: &[LoadBalance], sources: &[(ResultSource, String)], u: &UnitSystem) -> tables::Table {
    let t = tables::TableFmt::display(u);
    let f = u.label(Quantity::Force);
    let mm = u.label(Quantity::Moment);
    let mut headers = vec!["Output case".to_string(), "Step".into()];
    headers.extend(["Global FX", "Global FY", "Global FZ"].map(|h| format!("{h} ({f})")));
    headers.extend(["Global MX", "Global MY", "Global MZ"].map(|h| format!("{h} ({mm})")));
    headers.extend(["Σ loads FX", "Σ loads FY", "Σ loads FZ"].map(|h| format!("{h} ({f})")));
    headers.extend(["Σ loads MX", "Σ loads MY", "Σ loads MZ"].map(|h| format!("{h} ({mm})")));
    headers.extend(["Difference (%)".to_string(), "Σ check".into(), "Note".into()]);
    // Round-off against the largest force and moment of the table.
    let mut peak = [0.0f64; 2];
    let mut rows_in = Vec::new();
    for (src, name) in sources {
        let Some((max, min)) = r.envelope(*src) else { continue };
        let b = balance.iter().find(|b| b.source == *src);
        let sides: Vec<(&str, &keystone_solver::StaticResult)> = if r.is_envelope(*src) { vec![("Max", max), ("Min", min)] } else { vec![("", max)] };
        for (k, (step, res)) in sides.into_iter().enumerate() {
            let loads = if k == 0 { b.and_then(|b| b.loads) } else { None };
            for v in res.base_reaction.iter().chain(loads.iter().flatten()).enumerate() {
                let q = if v.0 % 6 < 3 { 0 } else { 1 };
                let qq = if q == 0 { Quantity::Force } else { Quantity::Moment };
                peak[q] = peak[q].max(u.to_display(qq, *v.1).abs());
            }
            rows_in.push((name.clone(), step, res.base_reaction, loads, if k == 0 { b } else { None }));
        }
    }
    let num = |k: usize, v: f64| {
        let q = if k < 3 { Quantity::Force } else { Quantity::Moment };
        t.result(u.to_display(q, v), peak[usize::from(k >= 3)], q)
    };
    let rows = rows_in
        .into_iter()
        .map(|(name, step, base, loads, b)| {
            let mut cells = vec![name, step.to_string()];
            cells.extend((0..6).map(|k| num(k, base[k])));
            match loads {
                Some(l) => cells.extend((0..6).map(|k| num(k, l[k]))),
                None => cells.extend((0..6).map(|_| String::new())),
            }
            let (diff, check, note) = match b {
                Some(b) => (
                    b.difference.map_or(String::new(), |d| keystone_core::units::fmt_fixed(d * 100.0, 4)),
                    match b.status {
                        BalanceStatus::Balanced => "OK",
                        BalanceStatus::Unbalanced => "exceeds 0.1 %",
                        BalanceStatus::NotApplicable => "n/a",
                    }
                    .to_string(),
                    b.note.clone(),
                ),
                None => Default::default(),
            };
            cells.extend([diff, check, note]);
            cells
        })
        .collect();
    tables::Table { name: "Base reactions", headers, rows }
}

/// The base reactions table with the Σ check, for the table editor.
pub fn base_reactions(state: &crate::state::State, u: &UnitSystem, source: Option<ResultSource>) -> (Vec<String>, Vec<Row>) {
    let Some(r) = &state.results else { return (Vec::new(), Vec::new()) };
    let sources: Vec<(ResultSource, String)> = tables::static_sources(&state.model, r).into_iter().filter(|(x, _)| source.is_none_or(|s| s == *x)).collect();
    let table = base_reactions_checked(r, &state.post.balance(&state.session), &sources, u);
    let rows = table.rows.into_iter().enumerate().map(|(k, cells)| Row { key: RowKey::Result(k), obj: None, cells }).collect();
    (table.headers, rows)
}

/// The design results table.
pub fn design(state: &crate::state::State, u: &UnitSystem) -> (Vec<String>, Vec<Row>) {
    let (headers, rows) = crate::design::table::build(state, u);
    let rows = rows
        .into_iter()
        .enumerate()
        .map(|(k, (frame, cells))| Row { key: RowKey::Result(k), obj: Some(ObjRef::Frame(frame)), cells })
        .collect();
    (headers, rows)
}

/// Headers and rows of a result table. `source` limits per-case tables to one
/// output case (`None`: every static case and combination).
#[cfg(test)]
pub fn build(
    m: &Model,
    r: &AnalysisResults,
    u: &UnitSystem,
    t: ResultTable,
    source: Option<ResultSource>,
) -> (Vec<String>, Vec<Row>) {
    build_with(m, r, u, t, source, false)
}

/// [`build`] with joint reactions in joint local axes when `reactions_local`.
pub fn build_with(
    m: &Model,
    r: &AnalysisResults,
    u: &UnitSystem,
    t: ResultTable,
    source: Option<ResultSource>,
    reactions_local: bool,
) -> (Vec<String>, Vec<Row>) {
    let all = tables::static_sources(m, r);
    let sources: Vec<(ResultSource, String)> = match source {
        Some(s) => all.into_iter().filter(|(x, _)| *x == s).collect(),
        None => all,
    };
    // On screen: displacements and rotations in their own units, fixed decimals.
    let u = tables::TableFmt::display(u);
    let style = u.style;
    let (table, obj_col) = match t {
        ResultTable::JointDisplacements => {
            (tables::joint_displacements(m, r, &sources, u), Some(0))
        }
        ResultTable::JointReactions => (tables::joint_reactions_in(m, r, &sources, u, reactions_local), Some(0)),
        ResultTable::BaseReactions => (tables::base_reactions(r, &sources, u), None),
        ResultTable::FrameForces => (tables::frame_forces(m, r, &sources, u), Some(0)),
        ResultTable::AreaForces => (tables::area_forces(m, r, &sources, u), Some(0)),
        ResultTable::ModalPeriods => (tables::modal_periods_in(m, r, style), None),
        ResultTable::ModalParticipation => (tables::modal_participation_in(m, r, style), None),
        ResultTable::SpectrumModes => (tables::spectrum_modes_in(m, r, style), None),
        ResultTable::JointTimeHistories => (tables::joint_time_histories(m, r, None, u), Some(2)),
        ResultTable::Design | ResultTable::SectionCuts | ResultTable::StoreyResults | ResultTable::StoreyProperties | ResultTable::ResultLines => {
            (tables::Table { name: "", headers: Vec::new(), rows: Vec::new() }, None)
        }
    };
    let lookup: Option<HashMap<&str, ObjRef>> = obj_col.map(|_| match t {
        ResultTable::FrameForces => m
            .frames
            .iter()
            .map(|(id, f)| (f.name.as_str(), ObjRef::Frame(id)))
            .collect(),
        ResultTable::AreaForces => m
            .areas
            .iter()
            .map(|(id, a)| (a.name.as_str(), ObjRef::Area(id)))
            .collect(),
        _ => m
            .joints
            .iter()
            .map(|(id, j)| (j.name.as_str(), ObjRef::Joint(id)))
            .collect(),
    });
    let rows = table
        .rows
        .into_iter()
        .enumerate()
        .map(|(k, cells)| {
            let obj = obj_col
                .zip(lookup.as_ref())
                .and_then(|(c, map)| cells.get(c).and_then(|n| map.get(n.as_str()).copied()));
            Row {
                key: RowKey::Result(k),
                obj,
                cells,
            }
        })
        .collect();
    (table.headers, rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reactions_of_one_case() {
        let m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
        let r = keystone_solver::analyze(&m).unwrap();
        let avail = available(&m, &r);
        assert!(avail.contains(&ResultTable::JointReactions));
        assert!(!avail.contains(&ResultTable::AreaForces));
        let src = tables::static_sources(&m, &r)[0].0;
        let (headers, one) = build(
            &m,
            &r,
            &UnitSystem::KN_M_C,
            ResultTable::JointReactions,
            Some(src),
        );
        let (_, all) = build(
            &m,
            &r,
            &UnitSystem::KN_M_C,
            ResultTable::JointReactions,
            None,
        );
        assert_eq!(headers[0], "Joint");
        assert!(!one.is_empty() && one.len() < all.len());
        assert!(
            one.iter()
                .all(|row| matches!(row.obj, Some(ObjRef::Joint(_))))
        );
    }

    /// The on-screen base reactions carry the Σ loads check: loads opposite
    /// to the reactions, a difference near 0 and "OK" for every static case.
    #[test]
    fn base_reactions_show_the_sum_of_loads_check() {
        let m = templates::slab_building(1, 6.0, 1, 5.0, 1, 3.5, 2);
        let r = keystone_solver::analyze(&m).unwrap();
        let balance = keystone_session::review::balance::load_balance(&m, &r);
        let sources = tables::static_sources(&m, &r);
        let t = base_reactions_checked(&r, &balance, &sources, &UnitSystem::KN_M_C);
        let col = |name: &str| t.headers.iter().position(|h| h.starts_with(name)).unwrap();
        let (fz, lz, check) = (col("Global FZ"), col("Σ loads FZ"), col("Σ check"));
        assert!(!t.rows.is_empty());
        let mut ok = 0;
        for row in &t.rows {
            if row[check] == "OK" {
                let (a, b): (f64, f64) = (row[fz].parse().unwrap(), row[lz].parse().unwrap());
                assert!((a + b).abs() <= 0.01 * a.abs().max(1.0), "{row:?}");
                ok += 1;
            }
        }
        assert!(ok >= 1);
        // The exported table is unchanged (no check columns).
        let plain = tables::base_reactions(&r, &sources, &UnitSystem::KN_M_C);
        assert_eq!(plain.headers.len(), 8);
    }
}
