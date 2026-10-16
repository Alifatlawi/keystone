//! Analysis messages window: the messages of the last analysis or command
//! (roadmap U2). Each one shows what is wrong, the likely cause and what to
//! do, with a button that selects and frames the objects it names and one
//! that opens the window that fixes it.

use super::*;
use crate::layout::commands::Cmd;
use keystone_core::message::{Severity, Topic};

/// The command that opens the window of a topic.
pub(crate) fn topic_command(t: Topic) -> Cmd {
    match t {
        Topic::Materials => Cmd::Materials,
        Topic::FrameSections => Cmd::FrameSections,
        Topic::ShellSections => Cmd::ShellSections,
        Topic::LoadPatterns => Cmd::LoadPatterns,
        Topic::LoadCases => Cmd::LoadCases,
        Topic::Combinations => Cmd::Combinations,
        Topic::ResponseSpectra => Cmd::Spectra,
        Topic::TimeFunctions => Cmd::TimeFunctions,
        Topic::AnalysisOptions => Cmd::AnalysisOptions,
        Topic::Diaphragms => Cmd::Diaphragms,
        Topic::AreaMesh => Cmd::AreaMesh,
        Topic::ModelCheck => Cmd::CheckModel,
        Topic::DesignPreferences => Cmd::SteelPreferences,
        Topic::DesignCombinations => Cmd::SteelCombos,
        Topic::FloorLoads => Cmd::FloorLoadAreas,
        Topic::SeismicLoads => Cmd::SeismicLoads,
        Topic::WindLoads => Cmd::WindLoads,
        Topic::Storeys => Cmd::Storeys,
        Topic::SectionCuts => Cmd::SectionCuts,
        Topic::MemberSets => Cmd::MemberSets,
        Topic::Supports => Cmd::Supports,
        Topic::Releases => Cmd::Releases,
    }
}

fn severity_text(ui: &Ui, s: Severity) -> RichText {
    match s {
        Severity::Error => RichText::new("Error").strong().color(ui.visuals().error_fg_color),
        Severity::Warning => RichText::new("Warning").strong().color(ui.visuals().warn_fg_color),
        Severity::Info => RichText::new("Note").weak(),
    }
}

pub(crate) fn messages_window(ctx: &Context, state: &mut State) {
    if !state.show_messages {
        return;
    }
    let mut open = true;
    let mut select: Option<Vec<keystone_core::message::ObjectRef>> = None;
    let mut run: Option<Cmd> = None;
    crate::util::dialog(ctx, "Analysis messages").open(&mut open).default_width(560.0).show(ctx, |ui| {
        let errors = state.messages.iter().filter(|m| m.severity == Severity::Error).count();
        let warnings = state.messages.iter().filter(|m| m.severity == Severity::Warning).count();
        ui.horizontal(|ui| {
            if errors + warnings > 0 {
                ui.label(RichText::new(format!("{errors} error(s), {warnings} warning(s)")).weak());
            }
            if ui.small_button("Copy all").on_hover_text("Copy every message with its cause and what to do as text").clicked() {
                let text: Vec<String> = state.messages.iter().flat_map(|m| m.lines()).collect();
                ui.ctx().copy_text(text.join("\n"));
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
            for (k, m) in state.messages.iter().enumerate() {
                if k > 0 && m.severity != Severity::Info {
                    ui.add_space(4.0);
                }
                if m.severity == Severity::Info && m.cause.is_none() && m.help.is_none() {
                    ui.label(&m.text);
                    continue;
                }
                ui.horizontal_wrapped(|ui| {
                    ui.label(severity_text(ui, m.severity));
                    ui.label(&m.text);
                });
                if let Some(c) = &m.cause {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(12.0);
                        ui.label(RichText::new(format!("Likely cause: {c}")).weak());
                    });
                }
                if let Some(h) = &m.help {
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(12.0);
                        ui.label(RichText::new(h).italics());
                    });
                }
                if !m.objects.is_empty() || m.open.is_some() {
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        if !m.objects.is_empty() {
                            let label = if m.objects.len() == 1 { "Select".to_string() } else { format!("Select {} objects", m.objects.len()) };
                            if ui.small_button(label).on_hover_text("Select the objects this message names and show them in the active window").clicked() {
                                select = Some(m.objects.clone());
                            }
                        }
                        if let Some(t) = m.open {
                            if ui.small_button(format!("Open {}", t.menu_path())).on_hover_text("Open the window that fixes this").clicked() {
                                run = Some(topic_command(t));
                            }
                        }
                    });
                }
            }
        });
    });
    if let Some(objects) = select {
        super::model_check::select(state, &objects);
        state.status = format!("{} object(s) selected from the message", objects.len());
    }
    if run.is_some() {
        state.run_command = run;
    }
    state.show_messages = open;
}
