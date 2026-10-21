//! Design chapters: the standard and combinations of the valid steel or
//! concrete design run, the status counts, the governing members and one
//! row per member with its ratio, governing check (clause) and combination.

use super::Ctx;
use crate::doc::{Chapter, RowStyle, Table};
use keystone_core::{ChapterSettings, Quantity};
use keystone_design::CheckStatus;
use keystone_design::common::member_rows::{MemberRow, RowKind};
use keystone_session::DesignKind;

/// Fills the chapter; false when the model has no members of the kind.
pub(crate) fn summary(ctx: &Ctx, kind: DesignKind, ch: &ChapterSettings, c: &mut Chapter) -> bool {
    if keystone_session::design::member_count(ctx.model, kind) == 0 {
        return false;
    }
    let what = match kind {
        DesignKind::Steel => "steel",
        DesignKind::Concrete => "concrete",
    };
    let Some(run) = ctx.session.valid_run(kind) else {
        c.note(format!("No {what} design results for the current analysis: run the analysis and the {what} design before printing the report."));
        return true;
    };
    let filter = ctx.group_filter(ch, c);
    let rows: Vec<&MemberRow> = run.rows.iter().filter(|r| filter.as_ref().is_none_or(|g| g.frame_ids.contains(&r.frame))).collect();
    let count = |f: fn(&CheckStatus) -> bool| rows.iter().filter(|r| f(&r.status)).count();
    let passed = count(|s| matches!(s, CheckStatus::Pass));
    let failed = count(|s| matches!(s, CheckStatus::Overstressed));
    let other = rows.len() - passed - failed;
    let max = rows.iter().filter_map(|r| r.ratio.map(|v| (v, r.frame_name.as_str()))).fold(None, |m: Option<(f64, &str)>, x| if m.is_none_or(|m| x.0 > m.0) { Some(x) } else { m });
    let combos: Vec<&str> = run.sources.iter().map(|s| ctx.model.source_name(*s)).collect();
    let mut kv = vec![
        ("Standard".to_string(), run.standard.clone()),
        ("Members checked".to_string(), rows.len().to_string()),
        ("Passed".to_string(), passed.to_string()),
        ("Overstressed (ratio above 1.0)".to_string(), failed.to_string()),
    ];
    if other > 0 {
        kv.push(("Not checked (outside the scope, no results)".to_string(), other.to_string()));
    }
    if let Some((v, name)) = max {
        kv.push(("Largest ratio".to_string(), format!("{} ({name})", ratio(v))));
    }
    kv.push((
        "Design combinations".to_string(),
        if combos.is_empty() { "-".into() } else { super::shorten_list(&combos.join(", "), "see the chapter Load combinations") },
    ));
    if run.envelope.is_some() {
        kv.push(("Design forces".to_string(), "envelope of the design combinations per station".into()));
    }
    c.key_values(kv);

    // The governing members first.
    let mut governing: Vec<&&MemberRow> = rows.iter().filter(|r| r.ratio.is_some()).collect();
    governing.sort_by(|a, b| b.ratio.partial_cmp(&a.ratio).unwrap_or(std::cmp::Ordering::Equal));
    governing.truncate(10);
    if rows.len() > 10 && !governing.is_empty() {
        let mut t = table(ctx, "Governing members (largest ratios)", kind);
        for r in governing {
            add_row(ctx, &mut t, r, kind);
        }
        c.table(t);
    }
    let mut t = table(ctx, &format!("{} design, all members", if kind == DesignKind::Steel { "Steel" } else { "Concrete" }), kind);
    for r in &rows {
        add_row(ctx, &mut t, r, kind);
    }
    c.table(t);
    c.note("Ratio: demand over design capacity of the governing check (for concrete beams designed for reinforcement: required over the largest allowed steel area). The governing check names the clause or equation of the standard; the full calculation of a member is in its check sheet (the chapter Check sheets prints those of the governing members, or of a chosen group).");
    true
}

fn ratio(v: f64) -> String {
    keystone_core::units::fmt_fixed(v, 3)
}

fn table(ctx: &Ctx, caption: &str, kind: DesignKind) -> Table {
    let l = ctx.unit(Quantity::Length);
    let mut headers = vec![
        ctx.naming.object("Frame").to_string(),
        "Section".into(),
        "Type".into(),
        "Ratio".into(),
        "Status".into(),
        "Governing check".into(),
        "Combination".into(),
        format!("Station ({l})"),
    ];
    if kind == DesignKind::Concrete {
        let a = ctx.unit(Quantity::SectionArea);
        headers.extend([format!("As top ({a})"), format!("As bottom ({a})"), format!("Av/s ({a}/m)"), "ρ".into()]);
    }
    Table::new(caption, headers)
}

fn add_row(ctx: &Ctx, t: &mut Table, r: &MemberRow, kind: DesignKind) {
    let opt_area = |v: Option<f64>| v.map_or(String::new(), |v| ctx.fmt(Quantity::SectionArea, v));
    let status = match &r.status {
        CheckStatus::NotSupported(why) => format!("Not supported: {why}"),
        s => s.label().to_string(),
    };
    let mut cells = vec![
        r.frame_name.clone(),
        r.section_name.clone(),
        match r.kind {
            RowKind::Steel => "Steel".to_string(),
            k => k.label().to_string(),
        },
        r.color_ratio.map_or(String::new(), ratio),
        status,
        r.governing.clone(),
        r.source.map_or(String::new(), |s| ctx.model.source_name(s).to_string()),
        r.station.map_or(String::new(), |x| ctx.fmt(Quantity::Length, x)),
    ];
    if kind == DesignKind::Concrete {
        // Av/s is m²/m: the section area unit per metre.
        cells.extend([opt_area(r.as_top), opt_area(r.as_bottom), opt_area(r.av_s), r.rho.map_or(String::new(), |v| keystone_core::units::fmt_fixed(v, 4))]);
    }
    let style = match r.status {
        CheckStatus::Overstressed => RowStyle::Warning,
        _ => RowStyle::Normal,
    };
    t.styled_row(cells, style);
}
