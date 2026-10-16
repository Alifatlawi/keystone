//! Results tables window with filtering and CSV export.

use crate::state::State;
use eframe::egui::{self, Context};
use egui_extras::{Column, TableBuilder};
use keystone_io::tables::results::{Table, TableFmt, all_tables_in, export_csv};
use std::sync::Arc;

#[derive(Default)]
pub struct TablesView {
    pub open: bool,
    selected: usize,
    filter: String,
    cache: Option<(usize, keystone_core::UnitSystem, Vec<Table>)>,
}

impl TablesView {
    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let Some(results) = state.results.clone() else {
            self.open = false;
            return;
        };
        let key = Arc::as_ptr(&results) as usize;
        let units = state.units();
        if self.cache.as_ref().is_none_or(|(k, u, _)| *k != key || *u != units) {
            let mut all = all_tables_in(&state.model, &results, TableFmt::display(&units));
            // On screen the base reactions carry the Σ loads check (CSV export keeps the plain table).
            if let Some(t) = all.iter_mut().find(|t| t.name == "Base reactions") {
                let sources = keystone_io::tables::results::static_sources(&state.model, &results);
                *t = crate::tables::results::base_reactions_checked(&results, &state.post.balance(&state.session), &sources, &units);
            }
            self.cache = Some((key, units, all));
        }
        let all = &self.cache.as_ref().unwrap().2;
        let mut open = true;
        crate::util::dialog(ctx, "Results tables").open(&mut open).default_size([900.0, 480.0]).show(ctx, |ui| {
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("table_pick").selected_text(all[self.selected.min(all.len() - 1)].name).width(240.0).show_ui(ui, |ui| {
                    for (k, t) in all.iter().enumerate() {
                        ui.selectable_value(&mut self.selected, k, format!("{} ({})", t.name, t.rows.len()));
                    }
                });
                ui.label("Filter");
                ui.add(egui::TextEdit::singleline(&mut self.filter).desired_width(160.0).hint_text("text in any column"));
                if ui.button("Export all tables to CSV…").clicked() {
                    if let Some(dir) = rfd::FileDialog::new().set_title("Choose a folder for CSV tables").pick_folder() {
                        match export_csv(&dir, &state.model, &results, &units) {
                            Ok(files) => state.status = format!("Wrote {} CSV files to {}", files.len(), dir.display()),
                            Err(e) => state.status = format!("Export failed: {e}"),
                        }
                    }
                }
            });
            ui.separator();
            let table = &all[self.selected.min(all.len() - 1)];
            let needle = self.filter.to_lowercase();
            let rows: Vec<&Vec<String>> = table
                .rows
                .iter()
                .filter(|r| needle.is_empty() || r.iter().any(|c| c.to_lowercase().contains(&needle)))
                .collect();
            ui.label(format!("{} row(s)", rows.len()));
            TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .auto_shrink(false)
                .columns(Column::auto().at_least(70.0), table.headers.len())
                .header(20.0, |mut header| {
                    for h in &table.headers {
                        header.col(|ui| {
                            ui.strong(h);
                        });
                    }
                })
                .body(|body| {
                    body.rows(18.0, rows.len(), |mut row| {
                        let r = rows[row.index()];
                        for c in r {
                            row.col(|ui| {
                                ui.monospace(c);
                            });
                        }
                    });
                });
        });
        self.open = open;
    }
}
