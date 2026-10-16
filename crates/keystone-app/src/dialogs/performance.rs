//! Tools › Performance report… : the anonymised profile of the open model
//! (counts and timings of the last analysis and design, peak memory), shown
//! before the user copies it or saves it to a file. Nothing is sent anywhere.

use crate::state::State;
use eframe::egui::{self, Context, RichText, Ui};
use serde_json::Value;

#[derive(Default)]
pub struct PerformanceReport {
    pub open: bool,
    /// The report shown: taken when the window opens and on Refresh.
    report: Option<Value>,
}

/// File name offered by Save….
pub const REPORT_FILE: &str = "keystone-performance-report.json";

fn count(v: &Value) -> String {
    v.as_u64().map_or("-".into(), |n| n.to_string())
}

fn ms(v: &Value) -> String {
    match v.as_f64() {
        None => "-".into(),
        Some(x) if x < 1000.0 => format!("{x:.1} ms"),
        Some(x) => format!("{:.2} s", x / 1e3),
    }
}

impl PerformanceReport {
    /// Opens the window with a fresh report of the session.
    pub fn open(&mut self, state: &State) {
        self.report = Some(state.session.performance_report());
        self.open = true;
    }

    /// The report as the JSON text that is copied or saved.
    pub fn json(&self) -> Option<String> {
        self.report.as_ref().and_then(|r| serde_json::to_string_pretty(r).ok())
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        let mut open = true;
        let mut refresh = false;
        crate::util::dialog(ctx, "Performance report").open(&mut open).collapsible(false).default_width(460.0).show(ctx, |ui| {
            let Some(r) = &self.report else { return };
            ui.label("Counts and timings of the open model, without names, coordinates, sections or loads, so it can be sent without the model. Nothing is sent automatically.");
            ui.add_space(6.0);
            summary(ui, r);
            ui.add_space(6.0);
            egui::CollapsingHeader::new("JSON").default_open(false).show(ui, |ui| {
                let mut text = self.json().unwrap_or_default();
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut text).code_editor().desired_width(f32::INFINITY).interactive(false));
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Copy JSON").clicked() {
                    if let Some(text) = self.json() {
                        ui.ctx().copy_text(text);
                        state.status = "Performance report copied to the clipboard".into();
                    }
                }
                if ui.button("Save…").clicked() {
                    if let Some(text) = self.json() {
                        if let Some(path) = rfd::FileDialog::new().add_filter("JSON", &["json"]).set_file_name(REPORT_FILE).save_file() {
                            state.status = match std::fs::write(&path, text) {
                                Ok(()) => format!("Saved the performance report to {}", path.display()),
                                Err(e) => format!("Could not save the performance report: {e}"),
                            };
                        }
                    }
                }
                if ui.button("Refresh").clicked() {
                    refresh = true;
                }
            });
        });
        if refresh {
            self.report = Some(state.session.performance_report());
        }
        self.open = open;
    }
}

/// The report's main figures as a two-column grid.
fn summary(ui: &mut Ui, r: &Value) {
    let m = &r["model"];
    let a = &r["analysis"];
    egui::Grid::new("performance_summary").num_columns(2).spacing([16.0, 4.0]).striped(true).show(ui, |ui| {
        let mut row = |label: &str, value: String| {
            ui.label(RichText::new(label).strong());
            ui.label(value);
            ui.end_row();
        };
        row(
            "Model",
            format!(
                "{} joints, {} frames ({} steel, {} concrete), {} areas",
                count(&m["joints"]),
                count(&m["frames"]),
                count(&m["frames_steel"]),
                count(&m["frames_concrete"]),
                count(&m["areas"])
            ),
        );
        let cases = &m["load_cases"];
        let n_cases: u64 = ["static", "modal", "response_spectrum", "time_history"].iter().filter_map(|k| cases[*k].as_u64()).sum();
        row("Loads", format!("{} load patterns, {n_cases} load cases, {} combinations", count(&m["load_patterns"]), count(&m["combinations"])));
        if a["equations"].is_null() {
            row("Analysis", "no results (run the analysis first)".into());
        } else {
            let modes = if a["modes"].is_null() { String::new() } else { format!(", {} modes", count(&a["modes"])) };
            row("Analysis", format!("{} equations, profile {} ({} MB){modes}", count(&a["equations"]), count(&a["profile"]), a["skyline_mb"]));
            if let Some(solver) = a["solver"].as_str() {
                let label = match solver {
                    "sparse" => "sparse (multithreaded)",
                    "skyline" => "skyline (reference)",
                    s => s,
                };
                row("Equation solver", format!("{label}, factor {} numbers ({} MB)", count(&a["factor_entries"]), a["factor_mb"]));
            }
        }
        let stages = r["stages_ms"].as_object();
        for (label, key) in [("Analysis time", "analysis"), ("Steel design", "design_steel"), ("Concrete design", "design_concrete")] {
            if let Some(v) = stages.and_then(|s| s.get(key)) {
                row(label, ms(v));
            }
        }
        if !r["design_members"].is_null() {
            row("Members designed", count(&r["design_members"]));
        }
        row("Peak memory", r["peak_rss_mb"].as_f64().map_or("not available".into(), |v| format!("{v:.0} MB (whole program)")));
        let p = &r["platform"];
        row(
            "Platform",
            format!("Keystone {}, {} {}, {} cores", r["program_version"].as_str().unwrap_or("?"), p["os"].as_str().unwrap_or("?"), p["arch"].as_str().unwrap_or("?"), count(&p["cores"])),
        );
    });
}
