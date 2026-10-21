//! Small input helpers that edit SI values in the user's display units.

use eframe::egui::{self, DragValue, Response, Ui};
use keystone_core::{Arena, EntityId, Named, Quantity, UnitSystem};
use std::collections::BTreeMap;
use std::sync::Arc;

mod footer;
pub use footer::*;

fn parameters_id() -> egui::Id {
    egui::Id::unique("keystone_parameters")
}

/// A number in a table cell: right-aligned, so digits line up down the
/// column (the unit belongs in the column header).
pub fn num_cell(ui: &mut Ui, text: impl Into<egui::WidgetText>) -> Response {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(text)).inner
}

/// A column header over numbers: strong and right-aligned like its cells.
pub fn num_header(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.strong(text.into())).inner
}

/// A preview strip of a colour scale (`colour(t)` for t from 0 to 1), `width` wide.
pub fn colour_scale(ui: &mut Ui, width: f32, colour: impl Fn(f64) -> [u8; 3]) -> Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, 12.0), egui::Sense::hover());
    let steps = 64;
    let mut mesh = egui::Mesh::default();
    for k in 0..=steps {
        let t = k as f64 / steps as f64;
        let [r, g, b] = colour(t);
        let c = egui::Color32::from_rgb(r, g, b);
        let x = rect.left() + rect.width() * t as f32;
        mesh.colored_vertex(egui::pos2(x, rect.top()), c);
        mesh.colored_vertex(egui::pos2(x, rect.bottom()), c);
        if k > 0 {
            let i = 2 * k as u32;
            mesh.add_triangle(i - 2, i - 1, i + 1);
            mesh.add_triangle(i - 2, i + 1, i);
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
    ui.painter().rect_stroke(rect, 0.0, egui::Stroke::new(1.0, crate::theme::colors(ui).control_line), egui::StrokeKind::Outside);
    response
}

/// Publishes the model's named parameters to the numeric fields (once per frame).
pub fn set_parameters(ctx: &egui::Context, params: &BTreeMap<String, f64>) {
    let current: Option<Arc<BTreeMap<String, f64>>> = ctx.data(|d| d.get_temp(parameters_id()));
    if current.as_deref() != Some(params) {
        ctx.data_mut(|d| d.insert_temp(parameters_id(), Arc::new(params.clone())));
    }
}

/// The named parameters published with [`set_parameters`].
pub fn parameters(ctx: &egui::Context) -> Arc<BTreeMap<String, f64>> {
    ctx.data(|d| d.get_temp(parameters_id())).unwrap_or_default()
}

/// What happened to the last text typed into a numeric field.
#[derive(Clone, Debug, PartialEq)]
enum Typed {
    /// A formula that evaluated to this value.
    Formula(String, f64),
    /// Text that could not be evaluated, and why.
    Error(String, String),
}

/// A drag value that also accepts formulas: `+ - * / ^`, parentheses,
/// `sqrt sin cos tan` (degrees), `pi` and the model's named parameters. The
/// formula is evaluated in the field's display units when the edit ends;
/// invalid text is not applied and shows its error on hover.
pub fn formula_value(ui: &mut Ui, value: &mut f64, suffix: &str, speed: f64) -> Response {
    let params = parameters(ui.ctx());
    let typed: std::cell::RefCell<Option<Typed>> = Default::default();
    let mut dv = DragValue::new(value).speed(speed).max_decimals(6).custom_parser(|text| match crate::drawing::expr::eval(text, &params) {
        Ok(v) => {
            if !crate::drawing::expr::is_plain_number(text) {
                *typed.borrow_mut() = Some(Typed::Formula(text.trim().to_string(), v));
            }
            Some(v)
        }
        Err(e) => {
            *typed.borrow_mut() = Some(Typed::Error(text.trim().to_string(), e));
            None
        }
    });
    if !suffix.is_empty() {
        dv = dv.suffix(format!(" {suffix}"));
    }
    let mut r = ui.add(dv);
    let key = r.id.with("typed_formula");
    if let Some(t) = typed.into_inner() {
        ui.data_mut(|d| d.insert_temp(key, t));
    } else if r.dragged() || r.changed() {
        ui.data_mut(|d| d.remove::<Typed>(key));
    }
    match ui.data(|d| d.get_temp::<Typed>(key)) {
        Some(Typed::Error(text, e)) if !r.has_focus() => {
            ui.painter().rect_stroke(r.rect.expand(1.0), 2.0, egui::Stroke::new(1.5, ui.visuals().error_fg_color), egui::StrokeKind::Outside);
            r = r.on_hover_text(format!("'{text}' was not applied: {e}"));
        }
        Some(Typed::Formula(text, v)) if !r.has_focus() => {
            r = r.on_hover_text(format!("{text} = {}", crate::util::fmt_num(v)));
        }
        _ => {}
    }
    r
}

/// Drag-value editor for an SI quantity shown in display units. Accepts
/// formulas and named parameters (see [`formula_value`]).
pub fn quantity(ui: &mut Ui, value_si: &mut f64, q: Quantity, units: &UnitSystem) -> Response {
    let mut v = units.to_display(q, *value_si);
    let speed = (v.abs() * 0.01).max(1e-3);
    let label = q.label(units);
    let r = formula_value(ui, &mut v, &label, speed);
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

/// A button as wide as its column, for the actions under a list (Add,
/// Copy, Delete …), so the buttons line up as one block.
pub struct ListButton<'a>(pub &'a str);

impl egui::Widget for ListButton<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
        ui.add_sized(size, egui::Button::new(self.0))
    }
}

/// [`ListButton`] added to `ui`.
pub fn list_button(ui: &mut Ui, text: &str) -> Response {
    ui.add(ListButton(text))
}

/// Two columns side by side with a vertical rule between them, as tall as
/// the taller column. (A plain `ui.separator()` in a row takes all the
/// height the window offers, which makes windows with more content under
/// the row grow on every frame.)
/// `column` is called for the left (0) and then the right (1) column.
pub fn two_columns(ui: &mut Ui, mut column: impl FnMut(&mut Ui, usize)) {
    let gap = ui.spacing().item_spacing.x;
    let row = ui.horizontal_top(|ui| {
        let l = ui.vertical(|ui| column(ui, 0)).response.rect;
        ui.add_space(gap);
        let r = ui.vertical(|ui| column(ui, 1)).response.rect;
        (l.right() + r.left()) / 2.0
    });
    let y = row.response.rect.y_range();
    ui.painter().vline(row.inner, y, ui.visuals().widgets.noninteractive.bg_stroke);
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
