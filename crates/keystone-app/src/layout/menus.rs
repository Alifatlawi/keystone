//! The menu bar, built from the command table.

use super::commands::{Cmd, Cmd::*, command};
use crate::app::KeystoneApp;
use crate::state::ViewPlane;
use eframe::egui::{self, RichText, Role, Ui, WidgetInfo};
use keystone_core::UnitSystem;

/// One line of a menu.
pub enum Entry {
    Cmd(Cmd),
    Sep,
    Sub(&'static str, &'static [Entry]),
    /// Content that depends on the model (lists of patterns, unit presets, ...).
    Custom(fn(&mut Ui, &mut KeystoneApp)),
    /// A short explanatory line.
    Note(&'static str),
}

use Entry::{Cmd as C, Custom, Note, Sep, Sub};

pub static MENUS: &[(&str, &[Entry])] = &[
    ("File", &[C(Home), Sep, C(New), C(NewFromExisting), C(Open), Sub("Open recent", &[Custom(crate::home::recent_menu)]), Sep, C(Save), C(SaveAs), Sep, C(ProjectInfo), C(Report), Sep, C(ImportSections), C(ImportTables), C(ExportTables), C(ExportCsv), C(ExportPicture), Sep, C(Quit)]),
    (
        "Edit",
        &[
            C(Undo),
            C(Redo),
            Sep,
            C(Delete),
            Sep,
            C(Move),
            C(Replicate),
            C(Mirror),
            C(DivideFrames),
            C(JoinFrames),
            C(MergeJoints),
            C(Extrude),
            C(CopyStorey),
            Sep,
            Sub("Edit joints", &[C(Disconnect), C(Connect), C(AlignJoints), C(RemoveUnusedJoints)]),
            Sub("Edit frames", &[C(TrimExtend)]),
            Sub("Edit areas", &[C(AddPointToAreaEdge), C(CurvedAreaEdges), C(AddOpening), C(DeleteOpenings)]),
            C(ChangeLabels),
        ],
    ),
    (
        "View",
        &[
            C(View3D),
            C(ViewPlan),
            C(ViewXZ),
            C(ViewYZ),
            C(GridUp),
            C(GridDown),
            Sep,
            C(Fit),
            C(FitAll),
            C(ZoomIn),
            C(ZoomOut),
            C(Perspective),
            C(SetViewAngles),
            Sep,
            C(Solid),
            C(Wire),
            C(FlyThrough),
            Sep,
            Sub("Windows", &[C(OneWindow), C(TwoSideBySide), C(TwoStacked), C(FourWindows)]),
            C(ToggleExplorer),
            C(ToggleInspector),
            C(ToggleTableEditor),
            C(History),
            Sep,
            C(SaveView),
            Sub("Saved views", &[Custom(saved_views)]),
            C(ManageViews),
            C(Clipping),
            Sep,
            C(ShowOnlySelection),
            C(HideSelection),
            C(ShowAll),
            Sub("Plan at storey", &[Custom(storey_plans)]),
            Sub("Plan or elevation at grid line", &[Custom(grid_line_views)]),
            Sub("Show only storey", &[Custom(storeys)]),
            C(ShowOnlyPlane),
            C(GuideLines),
            C(BackgroundLayers),
            Sep,
            Note("Display options and results apply to all windows."),
            Note("Views, clipping and hidden objects are per window."),
        ],
    ),
    (
        "Define",
        &[
            C(ProjectStandards),
            Sep,
            C(Grid),
            C(CoordSystems),
            C(Materials),
            C(FrameSections),
            C(SectionDesigner),
            C(SectionLists),
            C(MemberSets),
            C(ShellSections),
            C(Diaphragms),
            C(JointConstraints),
            C(NamedSets),
            C(Storeys),
            Sep,
            C(LoadPatterns),
            C(LoadCases),
            C(Combinations),
            C(ComboWizard),
            C(NotionalLoads),
            C(SeismicLoads),
            C(WindLoads),
            C(SnowLoads),
            C(PatternLiveLoads),
            C(EarthPressure),
            C(FloorLoadAreas),
            C(DisconnectGenerated),
            C(JointPatterns),
            Sep,
            C(Spectra),
            C(TimeFunctions),
            Sep,
            C(Groups),
            C(SectionCuts),
            C(ResultLines),
            Sep,
            C(Parameters),
        ],
    ),
    (
        "Draw",
        &[
            C(ToolSelect),
            C(ToolJoint),
            C(ToolFrame),
            C(ToolCurvedFrame),
            C(ToolArea),
            C(ToolAreaRect),
            C(CircularArea),
            Sub("Opening", &[C(ToolOpening), C(ToolOpeningRect), C(AddOpening)]),
            C(ToolLoadArea),
            C(DrawSectionCut),
            C(DrawResultLine),
            C(QuickDraw),
            Sub("Quick draw on the grid", &[C(QuickFrames), C(QuickBraces), C(QuickBeams), C(QuickAreas)]),
            Sub("Floors: draw, select, assign", &[C(DrawOnOne), C(DrawOnSimilar), C(DrawOnAll)]),
            Sub("Dimension", &[C(DimAligned), C(DimHorizontal), C(DimVertical), C(DimAngular), C(DimRadius), C(DimLevel), Sep, C(EditDimensions), C(ShowDimensions)]),
            Sep,
            Sub("Snap to", &[C(SnapJoints), C(SnapGrid), C(SnapEndsMid), C(SnapIntersections), C(SnapPerpendicular), C(SnapOnLine), C(SnapAreaMid), C(SnapGuides), C(SnapBackground)]),
            C(WorkPlane),
            C(GuideLines),
            Note("Shift: 0/45/90 degrees. Typed length + Enter: exact frame."),
            Sep,
            Custom(drawing_sections),
        ],
    ),
    (
        "Select",
        &[
            C(SelectAll),
            C(ClearSelection),
            C(PreviousSelection),
            C(InvertSelection),
            C(FindObject),
            Sep,
            C(SelectLasso),
            C(SelectPolygon),
            Sub("Shapes", &[C(SelectRhomboid), C(SelectEllipse), C(SelectRing)]),
            C(SelectIntersecting),
            Sub("Floors: draw, select, assign", &[C(DrawOnOne), C(DrawOnSimilar), C(DrawOnAll)]),
            Sep,
            C(SelectBySection),
            C(SelectByShellSection),
            C(SelectSupports),
            Sub("All of type", &[C(SelectAllJoints), C(SelectAllFrames), C(SelectAllAreas), C(SelectAllLoadAreas)]),
            Sep,
            C(SelectGroup),
            C(SelectProperty),
            C(SelectLabel),
            C(SelectCoordinates),
            C(SelectPlane),
            C(SelectPlanePoints),
            C(SelectPlanePolygon),
            Sep,
            C(SelectRule),
        ],
    ),
    (
        "Assign",
        &[
            C(Supports),
            Sub(
                "Joint supports",
                &[C(SupportFixed), C(SupportPinned), C(SupportRoller), C(SupportRollerX), C(SupportRollerY), Sep, C(SupportFree)],
            ),
            C(Releases),
            C(AssignSection),
            C(AssignShellSection),
            C(AreaMesh),
            C(AutoSelectList),
            C(PropertyModifiers),
            C(InsertionPoint),
            C(FrameLocalAxes),
            C(JointLocalAxes),
            Sep,
            Sub("Joint", &[C(AssignConstraints), C(JointLocalAxes), C(AssignJointPatterns)]),
            Sub("Frame", &[C(LineSprings), C(InsertionPoint), C(FrameLocalAxes)]),
            Sub("Area", &[C(AreaSprings), C(AreaEdges), C(AreaMesh)]),
            Sep,
            C(JointLoads),
            C(FrameLoads),
            C(AreaLoads),
            C(OpeningLoads),
            C(FreeLoads),
            C(FloorAreasFromSelection),
            Sep,
            C(GroupBrush),
            Sep,
            Note("Single joint springs and masses: properties panel, Assign tools."),
        ],
    ),
    ("Analyze", &[C(AnalysisOptions), C(Run), C(RunPanel), Sep, C(CheckModel), C(ModelReview), C(Messages), Sep, C(Buckling)]),
    (
        "Display",
        &[
            C(ShowModel),
            C(ShowDeformed),
            C(ShowForces),
            C(ShowReactions),
            C(ShowModes),
            C(ShowShellForces),
            C(MemberDiagrams),
            Sep,
            C(Tables),
            C(TimeHistoryPlot),
            Sub("Building", &[C(StoreyTable), C(StoreyPlot), C(SectionCutTable), C(ResultLineTable)]),
            Sep,
            Sub("Loads", &[Custom(load_patterns)]),
            C(ShowJoints),
            C(JointLabels),
            C(FrameLabels),
            C(SectionLabels),
            C(LocalAxes),
            C(ShowLoadAreas),
            C(TributaryMap),
            C(ShowMesh),
            C(ShowSectionCuts),
            C(ShowResultLines),
        ],
    ),
    (
        "Design",
        &[
            Sub("Steel frame design", &[C(SteelPreferences), C(SteelCombos), Sep, C(SteelStart), C(SteelDisplay), C(SteelClear), Sep, C(OptimiseSteel), C(VerifySections)]),
            Sub("Concrete frame design", &[C(ConcretePreferences), C(ConcreteCombos), Sep, C(ConcreteStart), C(ConcreteDisplay), C(ConcreteClear)]),
            Sub("Member sets", &[C(MemberSetFromSelection), C(DissolveMemberSets), C(GenerateMemberSets), Sep, C(MemberSets)]),
            C(LiveLoadReduction),
            Sep,
            C(DesignOverview),
            C(DesignTable),
            C(CheckSheet),
            C(DesignLabels),
            C(DesignByStatus),
            Sep,
            Sub("Serviceability", &[C(DeflectionCheck), C(DriftCheck)]),
            Sep,
            Note("Overwrites per member: properties panel, Design group."),
        ],
    ),
    ("Options", &[C(Colours), C(UnitsDecimals), Sub("Units", &[Custom(units)])]),
    ("Tools", &[C(CheckModel), C(ModelStatistics), C(PerformanceReport), C(MergeJoints), C(RemoveUnusedJoints), Sep, Sub("Measure", &[C(MeasureDistance), C(MeasureAngle), C(MeasureArea)]), Sep, C(ScriptConsole)]),
    ("Help", &[C(CommandPalette), C(Shortcuts), C(Documentation), Sep, C(About)]),
];

/// The drawing section pickers.
fn drawing_sections(ui: &mut Ui, app: &mut KeystoneApp) {
    let s = &mut app.state;
    ui.horizontal(|ui| {
        ui.label("Frame section");
        crate::widgets::pick(ui, "menu_draw_section", &mut s.active_section, &s.session.model.sections);
    });
    if !s.model.shell_sections.is_empty() {
        ui.horizontal(|ui| {
            ui.label("Shell section");
            crate::widgets::pick(ui, "menu_draw_shell", &mut s.active_shell_section, &s.session.model.shell_sections);
        });
    }
}

/// One entry per saved view: restore it into the active window.
fn saved_views(ui: &mut Ui, app: &mut KeystoneApp) {
    if app.state.saved_views.is_empty() {
        ui.label(RichText::new("No saved views").weak());
        return;
    }
    let mut restore = None;
    for (k, v) in app.state.saved_views.iter().enumerate() {
        if ui.button(&v.name).on_hover_text("Show this view in the active window").clicked() {
            restore = Some(k);
        }
    }
    if let Some(k) = restore {
        app.state.restore_view(k);
        ui.close();
    }
}

/// One entry per storey (Define › Storeys…, else the grid levels): show only
/// that storey in the active window.
fn storeys(ui: &mut Ui, app: &mut KeystoneApp) {
    let n = crate::views::storey_ranges(&app.state.model).len();
    if n == 0 {
        ui.label(RichText::new("No storeys and no Z grid levels").weak());
        return;
    }
    for k in 0..n {
        if ui.button(crate::views::storey_label(&app.state.model, k)).clicked() {
            super::commands::show_only_storey(app, k);
            ui.close();
        }
    }
}

/// One entry per storey (top first): the active window shows the plan at its floor.
fn storey_plans(ui: &mut Ui, app: &mut KeystoneApp) {
    let rows: Vec<(String, f64)> = app.state.model.storeys_bottom_up().into_iter().rev().map(|(_, s)| (s.name.clone(), s.elevation)).collect();
    if rows.is_empty() {
        ui.label(RichText::new("No storeys: Define › Storeys (floors)…").weak());
        return;
    }
    for (name, z) in rows {
        if ui.button(&name).clicked() {
            super::commands::plan_at(app, z);
            ui.close();
        }
    }
}

/// Per grid system and direction, one entry per grid line: the active
/// window shows the plan at a Z line or the elevation along an X or Y line
/// (also of rotated systems) or a radial line.
fn grid_line_views(ui: &mut Ui, app: &mut KeystoneApp) {
    let grid = app.state.model.grid.clone();
    let units = app.state.units();
    let f = |v: f64| crate::util::fmt_num(units.to_display(keystone_core::Quantity::Length, v));
    let mut chosen = None;
    for (s, def) in grid.all().iter().enumerate() {
        ui.menu_button(&def.name, |ui| {
            let names = def.kind.axis_names();
            for axis in 0..3 {
                if def.lines[axis].is_empty() || (def.kind == keystone_core::GridKind::Cylindrical && axis == 0) {
                    continue;
                }
                let title = match (def.kind, axis) {
                    (_, 2) if def.is_inclined() => "Inclined levels".to_string(),
                    (_, 2) => "Plans".to_string(),
                    (keystone_core::GridKind::Cylindrical, _) => "Elevations along radial lines".to_string(),
                    _ => format!("Elevations along {} lines", names[axis]),
                };
                ui.label(RichText::new(title).weak());
                for (k, l) in def.lines[axis].iter().enumerate() {
                    let at = if def.kind.is_angle(axis) { format!("{}°", crate::util::fmt_num(l.ordinate)) } else { format!("{} {}", f(l.ordinate), units.length.label()) };
                    if ui.button(format!("{}   {} = {at}", l.label, names[axis])).clicked() {
                        chosen = Some(match (s, axis) {
                            (0, 0) => ViewPlane::ElevationYZ(k),
                            (0, 1) => ViewPlane::ElevationXZ(k),
                            (0, _) => ViewPlane::Plan(k),
                            _ => ViewPlane::SystemLine { system: s as u16, axis: axis as u8, line: k as u16 },
                        });
                    }
                }
            }
        });
    }
    if let Some(v) = chosen {
        app.set_view(v);
        ui.close();
    }
}

/// One entry per load pattern: show its loads in every window.
fn load_patterns(ui: &mut Ui, app: &mut KeystoneApp) {
    let s = &mut app.state;
    if ui.add(egui::Button::selectable(s.display.loads.is_none(), "None")).clicked() {
        s.display.loads = None;
        ui.close();
    }
    for (id, p) in s.session.model.patterns.iter() {
        if ui.add(egui::Button::selectable(s.display.loads == Some(id), &p.name)).clicked() {
            s.display.loads = Some(id);
            ui.close();
        }
    }
}

fn units(ui: &mut Ui, app: &mut KeystoneApp) {
    let current = app.state.units();
    for u in UnitSystem::PRESETS {
        if ui.add(egui::Button::selectable(current == u, u.to_string())).clicked() {
            app.state.set_units(u);
            ui.close();
        }
    }
}

pub(crate) fn entries(ui: &mut Ui, app: &mut KeystoneApp, list: &[Entry]) {
    let ctx = ui.ctx().clone();
    for e in list {
        match e {
            Entry::Cmd(id) => {
                let c = command(*id);
                let enabled = c.is_enabled(&app.state);
                let mut button = match c.checked {
                    Some(_) => egui::Button::selectable(c.is_checked(app), c.label),
                    None => egui::Button::new(c.label),
                };
                if let Some(s) = &c.shortcut {
                    button = button.shortcut_text(ctx.format_shortcut(s));
                }
                let r = ui.add_enabled(enabled, button);
                let tip = c.hover_text(&ctx);
                let r = r.on_hover_text(&tip).on_disabled_hover_text(&tip);
                if r.clicked() {
                    if let Some(f) = c.execute {
                        f(app, &ctx);
                    }
                    ui.close();
                }
            }
            Sep => {
                ui.separator();
            }
            Sub(title, list) => {
                ui.menu_button(*title, |ui| entries(ui, app, list));
            }
            Custom(f) => f(ui, app),
            Note(text) => {
                ui.label(RichText::new(*text).size(11.5).weak());
            }
        }
    }
}

/// The menu bar.
pub fn menu_bar(ui: &mut Ui, app: &mut KeystoneApp) {
    egui::MenuBar::new().ui(ui, |ui| {
        for (title, list) in MENUS {
            let r = ui.menu_button(*title, |ui| {
                ui.set_min_width(220.0);
                entries(ui, app, list);
            });
            if *title == "Select" {
                // The tool strip's "Select" button keeps that accessible name.
                r.response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Select menu"));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::commands::COMMANDS;
    use std::collections::HashSet;

    fn collect(list: &[Entry], out: &mut HashSet<Cmd>) {
        for e in list {
            match e {
                Entry::Cmd(c) => {
                    out.insert(*c);
                }
                Sub(_, l) => collect(l, out),
                _ => {}
            }
        }
    }

    #[test]
    fn every_command_is_in_a_menu() {
        let mut seen = HashSet::new();
        for (_, list) in MENUS {
            collect(list, &mut seen);
        }
        for c in COMMANDS {
            assert!(seen.contains(&c.id), "{:?} is in no menu", c.id);
        }
        let titles: Vec<&str> = MENUS.iter().map(|m| m.0).collect();
        assert_eq!(titles, ["File", "Edit", "View", "Define", "Draw", "Select", "Assign", "Analyze", "Display", "Design", "Options", "Tools", "Help"]);
    }
}
