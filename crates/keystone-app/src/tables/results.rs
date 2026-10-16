//! Read-only result tables, built with the shared `keystone_io::tables::results` builders.

use super::schema::{ObjRef, ResultTable, Row, RowKey};
use keystone_core::*;
use keystone_io::tables::results as tables;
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
pub fn build(
    m: &Model,
    r: &AnalysisResults,
    u: &UnitSystem,
    t: ResultTable,
    source: Option<ResultSource>,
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
        ResultTable::JointReactions => (tables::joint_reactions(m, r, &sources, u), Some(0)),
        ResultTable::BaseReactions => (tables::base_reactions(r, &sources, u), None),
        ResultTable::FrameForces => (tables::frame_forces(m, r, &sources, u), Some(0)),
        ResultTable::AreaForces => (tables::area_forces(m, r, &sources, u), Some(0)),
        ResultTable::ModalPeriods => (tables::modal_periods_in(m, r, style), None),
        ResultTable::ModalParticipation => (tables::modal_participation_in(m, r, style), None),
        ResultTable::SpectrumModes => (tables::spectrum_modes_in(m, r, style), None),
        ResultTable::JointTimeHistories => (tables::joint_time_histories(m, r, None, u), Some(2)),
        ResultTable::Design | ResultTable::SectionCuts | ResultTable::StoreyResults | ResultTable::StoreyProperties => {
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
}
