//! The design results table: one row per designed member.

use super::{RowKind, valid_runs};
use crate::state::State;
use keystone_core::*;
use keystone_design::CheckStatus;

/// True when there are design results to tabulate.
pub fn available(state: &State) -> bool {
    valid_runs(state).next().is_some()
}

/// Headers and rows (frame, cells) of the design results table.
pub fn build(state: &State, u: &UnitSystem) -> (Vec<String>, Vec<(FrameId, Vec<String>)>) {
    let (_, area) = super::display::rebar_area(u, 0.0);
    let (_, per_len) = super::display::rebar_area_per_length(u, 0.0);
    let headers = vec![
        "Frame".to_string(),
        "Design".into(),
        "Section".into(),
        "Status".into(),
        "Ratio".into(),
        "Combination".into(),
        format!("Station ({})", u.length.label()),
        "Governing".into(),
        format!("As top ({area})"),
        format!("As bottom ({area})"),
        format!("Av/s ({per_len})"),
        "Code".into(),
        "Notes".into(),
    ];
    let m = &state.model;
    let mut rows = Vec::new();
    for run in valid_runs(state) {
        for r in &run.rows {
            let opt = |v: Option<f64>| v.map(|x| super::display::fmt_rebar(u, x)).unwrap_or_default();
            let notes = match &r.status {
                CheckStatus::NotSupported(reason) => reason.clone(),
                _ => r.notes.join("; "),
            };
            let kind = match r.kind {
                RowKind::Steel => "Steel".to_string(),
                k => k.label().to_string(),
            };
            rows.push((
                r.frame,
                vec![
                    r.frame_name.clone(),
                    kind,
                    r.section_name.clone(),
                    r.status.label().to_string(),
                    r.ratio.map(|x| format!("{x:.3}")).unwrap_or_default(),
                    r.source.map(|s| run.source_name(m, s).to_string()).unwrap_or_default(),
                    r.station.map(|x| keystone_io::tables::results::fmt_num(u.to_display(Quantity::Length, x))).unwrap_or_default(),
                    r.governing.clone(),
                    opt(r.as_top),
                    opt(r.as_bottom),
                    r.av_s.map(|x| super::sheet::fmt_value(super::display::rebar_area_per_length(u, x).0)).unwrap_or_default(),
                    run.standard.clone(),
                    notes,
                ],
            ));
        }
    }
    (headers, rows)
}
