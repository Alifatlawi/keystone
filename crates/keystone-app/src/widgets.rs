//! Small input helpers that edit SI values in the user's display units.

use eframe::egui::{self, DragValue, Response, Ui};
use keystone_core::{Arena, EntityId, Named, Quantity, UnitSystem};

/// Drag-value editor for an SI quantity shown in display units.
pub fn quantity(ui: &mut Ui, value_si: &mut f64, q: Quantity, units: &UnitSystem) -> Response {
    let mut v = units.to_display(q, *value_si);
    let speed = (v.abs() * 0.01).max(1e-3);
    let label = q.label(units);
    let mut dv = DragValue::new(&mut v).speed(speed).max_decimals(6);
    if !label.is_empty() {
        dv = dv.suffix(format!(" {label}"));
    }
    let r = ui.add(dv);
    if r.changed() {
        *value_si = units.from_display(q, v);
    }
    r
}

/// Same as [`quantity`] but with a label to its left, for use inside a two-column `Grid`.
pub fn quantity_row(ui: &mut Ui, label: &str, value_si: &mut f64, q: Quantity, units: &UnitSystem) -> Response {
    ui.label(label);
    let r = quantity(ui, value_si, q, units);
    ui.end_row();
    r
}

/// Combo box over the named items of an arena.
pub fn pick<I: EntityId, T: Named>(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    selected: &mut Option<I>,
    items: &Arena<I, T>,
) -> bool {
    let current = selected.and_then(|s| items.get(s)).map(|t| t.name().to_string()).unwrap_or_else(|| "—".into());
    let mut changed = false;
    egui::ComboBox::from_id_salt(id_salt).selected_text(current).show_ui(ui, |ui| {
        for (id, item) in items.iter() {
            if ui.selectable_label(*selected == Some(id), item.name()).clicked() {
                *selected = Some(id);
                changed = true;
            }
        }
    });
    changed
}

/// A comma/space separated list of numbers (display units) ↔ SI vector.
pub fn parse_list(text: &str, q: Quantity, units: &UnitSystem) -> Result<Vec<f64>, String> {
    let mut out = Vec::new();
    for tok in text.split(|c: char| c == ',' || c.is_whitespace()).filter(|t| !t.is_empty()) {
        let v: f64 = tok.parse().map_err(|_| format!("'{tok}' is not a number"))?;
        out.push(units.from_display(q, v));
    }
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    Ok(out)
}

/// First unused name of the form `{prefix}1`, `{prefix}2`, ...
pub fn numbered_name<I: EntityId, T: Named>(items: &Arena<I, T>, prefix: &str) -> String {
    (1..).map(|n| format!("{prefix}{n}")).find(|c| items.find(c).is_none()).unwrap()
}

pub fn format_list(values: &[f64], q: Quantity, units: &UnitSystem) -> String {
    values.iter().map(|&v| keystone_io::tables::fmt_num(units.to_display(q, v))).collect::<Vec<_>>().join(", ")
}
