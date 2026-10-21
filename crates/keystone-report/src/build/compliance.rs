//! The "Code compliance" chapter: the compliance record of the session
//! ([`keystone_session::review::compliance`]) with one sub-chapter per
//! topic, each check printed with its clause and code edition, its inputs,
//! result, limit and status, then the findings of the checks that do not
//! pass and what could not be checked.

use super::Ctx;
use crate::doc::{Chapter, RowStyle, Table};
use keystone_session::review::Status;
use keystone_session::review::compliance::{NOT_A_CODE, Topic};

pub(crate) fn chapter(ctx: &Ctx, c: &mut Chapter) {
    let record = ctx.session.compliance();
    let u = ctx.units;
    let mut kv = Vec::new();
    kv.push(("Seismic loads".to_string(), record.seismic_code.clone().unwrap_or_else(|| "none defined".into())));
    let editions = record.editions();
    kv.push(("Code editions of the checks".to_string(), if editions.is_empty() { "-".into() } else { editions.join(", ") }));
    let counts = Status::ALL.map(|s| record.checks.iter().filter(|k| k.status == s).count());
    kv.push((
        "Lines".to_string(),
        format!("{} ({} pass, {} warning, {} fail, {} note)", record.checks.len(), counts[3], counts[1], counts[0], counts[2]),
    ));
    c.key_values(kv);
    if !record.analysed {
        c.note("No analysis results: run the analysis to fill this chapter.");
        return;
    }
    c.paragraph(
        "Each line states the clause and the code edition it applies, the numbers it is computed from, the result and the limit. \
The checks read the analysis results and the program's own checks (storey results, the storey drift check, the spectrum scaling the analysis applied, \
the modal results and Σ loads = Σ reactions); limits are code values except where the line says \"Keystone check\".",
    );
    for topic in Topic::ALL {
        let checks: Vec<_> = record.topic(topic).collect();
        if checks.is_empty() {
            continue;
        }
        c.heading(topic.label());
        let mut t = Table::new(topic.label(), vec!["Check".into(), "Clause".into(), "Inputs".into(), "Result".into(), "Limit".into(), "Status".into()]);
        for k in &checks {
            let clause = if k.code == NOT_A_CODE { k.code.clone() } else { k.reference() };
            let style = match k.status {
                Status::Fail | Status::Warn => RowStyle::Warning,
                _ => RowStyle::Normal,
            };
            t.styled_row(vec![k.title.clone(), clause, k.inputs_text(&u), k.result_text(&u), k.limit_text(&u), k.status.label().to_string()], style);
        }
        c.table(t);
        // The findings of lines that do not pass (a pass says what its status says).
        for k in checks.iter().filter(|k| k.status != Status::Pass && !k.message.is_empty()) {
            c.note(format!("{} ({}): {}", k.title, k.status.label(), k.message));
        }
    }
    if !record.notes.is_empty() {
        c.heading("Not checked");
        for n in &record.notes {
            c.paragraph(n.clone());
        }
    }
}
