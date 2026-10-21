//! Right-click on an object: the information window (geometry, assignments,
//! loads of the current pattern, results). Right-click on empty space: a small
//! context menu with view commands.

use super::commands::{Cmd, first_source};
use super::menus::{Entry, entries};
use crate::app::KeystoneApp;
use crate::state::State;
use crate::viewport::Picked;
use eframe::egui::{self, Context, Pos2, RichText, Ui};
use keystone_core::*;
use crate::util::fmt_num;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InfoTab {
    #[default]
    Geometry,
    Assignments,
    Loads,
    Results,
    Design,
}

#[derive(Default)]
pub struct InfoPopup {
    pub target: Option<Picked>,
    pub tab: InfoTab,
    pub pos: Pos2,
    pattern: Option<PatternId>,
    /// Context menu position (empty-space right-click) and the frame it opened in.
    pub menu: Option<(Pos2, u64)>,
}

static CONTEXT: &[Entry] = &[
    Entry::Cmd(Cmd::Fit),
    Entry::Sep,
    Entry::Cmd(Cmd::View3D),
    Entry::Cmd(Cmd::ViewPlan),
    Entry::Cmd(Cmd::ViewXZ),
    Entry::Cmd(Cmd::ViewYZ),
    Entry::Sep,
    Entry::Cmd(Cmd::Solid),
    Entry::Cmd(Cmd::Wire),
    Entry::Cmd(Cmd::FlyThrough),
    Entry::Sep,
    Entry::Cmd(Cmd::ClearSelection),
];

impl InfoPopup {
    pub fn open(&mut self, pos: Pos2, picked: Option<Picked>, frame: u64) {
        match picked {
            Some(p) => {
                self.target = Some(p);
                self.pos = pos;
                self.menu = None;
            }
            None => self.menu = Some((pos, frame)),
        }
    }
}

fn len(u: &UnitSystem, v: f64) -> String {
    u.format(Quantity::Length, v)
}

fn point(u: &UnitSystem, p: [f64; 3]) -> String {
    format!("({}, {}, {}) {}", len(u, p[0]), len(u, p[1]), len(u, p[2]), u.length.label())
}

fn grid(ui: &mut Ui, id: &str, rows: &[(String, String)]) {
    egui::Grid::new(id).num_columns(2).striped(true).spacing([16.0, 3.0]).show(ui, |ui| {
        for (k, v) in rows {
            ui.label(RichText::new(k).weak());
            ui.label(v);
            ui.end_row();
        }
    });
}

fn title(m: &Model, p: Picked) -> Option<String> {
    Some(match p {
        Picked::Joint(j) => format!("{} {}", crate::terms::object(m, "Joint"), m.joints.get(j)?.name),
        Picked::Frame(f) => format!("{} {}", crate::terms::object(m, "Frame"), m.frames.get(f)?.name),
        Picked::Area(a) => format!("{} {}", crate::terms::object(m, "Area"), m.areas.get(a)?.name),
    })
}

/// The names of the set flags (`names`: degrees of freedom or member forces).
fn dofs(names: [&str; 6], flags: &[bool; 6]) -> String {
    let on: Vec<&str> = names.iter().zip(flags).filter(|(_, f)| **f).map(|(n, _)| *n).collect();
    if on.is_empty() { "none".into() } else { on.join(" ") }
}

fn geometry(s: &State, p: Picked) -> Vec<(String, String)> {
    let m = &s.model;
    let u = s.units();
    match p {
        Picked::Joint(j) => {
            let jt = &m.joints[j];
            let frames = m.frames.values().filter(|f| f.joint_i == j || f.joint_j == j).count();
            let areas = m.areas.values().filter(|a| a.joints.contains(&j)).count();
            vec![("Position".into(), point(&u, jt.position)), ("Connected frames".into(), frames.to_string()), ("Connected areas".into(), areas.to_string())]
        }
        Picked::Frame(f) => {
            let fr = &m.frames[f];
            let (a, b) = m.frame_endpoints(f);
            vec![
                ("Joint i".into(), format!("{}  {}", m.joints.name_of(fr.joint_i), point(&u, a))),
                ("Joint j".into(), format!("{}  {}", m.joints.name_of(fr.joint_j), point(&u, b))),
                ("Length".into(), format!("{} {}", len(&u, m.frame_length(f)), u.length.label())),
            ]
            .into_iter()
            .chain(m.frame_arc(f).map(|arc| {
                let n = m.frame_points(f).len() - 1;
                (
                    "Curve".into(),
                    format!("arc, radius {} {}, {:.1}°, {n} segments", len(&u, arc.radius), u.length.label(), arc.angle.to_degrees()),
                )
            }))
            .collect()
        }
        Picked::Area(a) => {
            let ar = &m.areas[a];
            let pts = m.area_points(a);
            let joints: Vec<&str> = ar.joints.iter().map(|&j| m.joints.name_of(j)).collect();
            vec![
                ("Joints".into(), joints.join(", ")),
                ("Area".into(), format!("{} {}", u.format(Quantity::Area, m.area_size(a)), Quantity::Area.label(&u))),
                ("Corners".into(), pts.len().to_string()),
            ]
        }
    }
}

fn assignments(s: &State, p: Picked) -> Vec<(String, String)> {
    let m = &s.model;
    let u = s.units();
    match p {
        Picked::Joint(j) => {
            let jt = &m.joints[j];
            let springs = jt.spring.iter().any(|&k| k > 0.0);
            let mass = jt.mass.iter().any(|&k| k > 0.0);
            vec![
                ("Restraints".into(), dofs(crate::terms::global_dofs(m), &jt.restraint)),
                ("Springs".into(), if springs { "assigned".into() } else { "none".into() }),
                ("Additional mass".into(), if mass { format!("{} {}", u.format(Quantity::Mass, jt.mass[0]), Quantity::Mass.label(&u)) } else { "none".into() }),
                ("Diaphragm".into(), jt.diaphragm.map(|d| m.diaphragms.name_of(d).to_string()).unwrap_or_else(|| "none".into())),
            ]
        }
        Picked::Frame(f) => {
            let fr = &m.frames[f];
            let sec = m.sections.get(fr.section);
            vec![
                ("Section".into(), m.sections.name_of(fr.section).to_string()),
                ("Material".into(), sec.map(|x| m.materials.name_of(x.material).to_string()).unwrap_or_default()),
                ("Releases at i".into(), dofs(crate::terms::forces(m), &fr.releases.i)),
                ("Releases at j".into(), dofs(crate::terms::forces(m), &fr.releases.j)),
                ("Local axis angle".into(), format!("{} deg", fmt_num(fr.angle))),
                ("End offsets".into(), format!("i {}  j {} {} (rigid {})", len(&u, fr.offsets.i), len(&u, fr.offsets.j), u.length.label(), fmt_num(fr.offsets.rigid_factor))),
            ]
        }
        Picked::Area(a) => {
            let ar = &m.areas[a];
            let sec = m.shell_sections.get(ar.section);
            let mut rows = vec![
                ("Shell section".into(), m.shell_sections.name_of(ar.section).to_string()),
                ("Thickness".into(), sec.map(|x| format!("{} {}", len(&u, x.thickness), u.length.label())).unwrap_or_default()),
                ("Material".into(), sec.map(|x| m.materials.name_of(x.material).to_string()).unwrap_or_default()),
            ];
            if let Some(x) = sec.filter(|x| x.ribs.is_some()) {
                rows[1].0 = "Topping".into();
                rows.push(("Slab".into(), format!("{}, depth {} {}", x.type_label(), len(&u, x.depth()), u.length.label())));
            }
            if !ar.edges.is_empty() {
                rows.push(("Edges".into(), ar.edges.iter().map(|e| e.summary(m)).collect::<Vec<_>>().join("; ")));
            }
            rows
        }
    }
}

fn loads(s: &State, p: Picked, pattern: PatternId) -> Vec<(String, String)> {
    let m = &s.model;
    let u = s.units();
    let f = |q: Quantity, v: f64| format!("{} {}", fmt_num(u.to_display(q, v)), q.label(&u));
    let mut out = Vec::new();
    match p {
        Picked::Joint(j) => {
            for l in m.joint_loads.iter().filter(|l| l.pattern == pattern && l.joint == j) {
                let names = if l.local { ["F1", "F2", "F3", "M1", "M2", "M3"] } else { ["Fx", "Fy", "Fz", "Mx", "My", "Mz"] };
                if let Some(sys) = l.system.as_deref().filter(|_| !l.local) {
                    out.push(("Coordinate system".into(), sys.to_string()));
                }
                for (k, n) in names.iter().enumerate() {
                    if l.values[k] != 0.0 {
                        out.push((n.to_string(), f(if k < 3 { Quantity::Force } else { Quantity::Moment }, l.values[k])));
                    }
                }
            }
        }
        Picked::Frame(fr) => {
            for l in m.frame_loads.iter().filter(|l| l.pattern == pattern && l.frame == fr) {
                out.push(crate::dialogs::loads::frame_load_line(m, l, &u));
            }
        }
        Picked::Area(a) => {
            for l in m.area_loads.iter().filter(|l| l.pattern == pattern && l.area == a) {
                out.push(crate::dialogs::loads::area_load_line(m, l, &u));
            }
        }
    }
    out
}

/// A table with a header row; the first column is left-aligned, numbers right-aligned.
fn table(ui: &mut Ui, id: &str, header: &[&str], rows: &[Vec<String>]) {
    egui::Grid::new(id).num_columns(header.len()).striped(true).spacing([14.0, 3.0]).show(ui, |ui| {
        for h in header {
            ui.label(RichText::new(*h).weak());
        }
        ui.end_row();
        for row in rows {
            for (k, cell) in row.iter().enumerate() {
                if k == 0 {
                    ui.label(cell);
                } else {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.monospace(cell));
                }
            }
            ui.end_row();
        }
    });
}

fn results_table(ui: &mut Ui, s: &State, target: Picked, max: &keystone_solver::StaticResult, min: &keystone_solver::StaticResult) {
    let u = s.units();
    let envelope = !std::ptr::eq(max, min);
    let num = |q: Quantity, v: f64| fmt_num(u.to_display(q, if v.abs() < 1e-9 { 0.0 } else { v }));
    match target {
        Picked::Joint(j) => {
            let unit = |k: usize| if k < 3 { u.length.label().to_string() } else { "rad".to_string() };
            let rows: Vec<Vec<String>> = (0..6)
                .filter_map(|k| {
                    let a = max.displacements.get(&j)?[k];
                    let q = if k < 3 { Quantity::Length } else { Quantity::Angle };
                    let v = |x: f64| if k < 3 { num(q, x) } else { format!("{x:.4e}") };
                    let mut row = vec![format!("{} ({})", crate::terms::global_dofs(&s.model)[k], unit(k)), v(a)];
                    if envelope {
                        row.push(v(min.displacements.get(&j).map_or(0.0, |d| d[k])));
                    }
                    Some(row)
                })
                .collect();
            if rows.is_empty() {
                ui.label(RichText::new("No results for this joint.").weak());
            } else {
                table(ui, "info_disp", if envelope { &["Displacement", "Max", "Min"] } else { &["Displacement", "Value"] }, &rows);
            }
            if let Some(r) = max.reactions.get(&j) {
                ui.add_space(6.0);
                let rows: Vec<Vec<String>> = ["Fx", "Fy", "Fz", "Mx", "My", "Mz"]
                    .iter()
                    .enumerate()
                    .map(|(k, n)| {
                        let q = if k < 3 { Quantity::Force } else { Quantity::Moment };
                        let mut row = vec![format!("{n} ({})", q.label(&u)), num(q, r[k])];
                        if envelope {
                            row.push(num(q, min.reactions.get(&j).map_or(0.0, |m| m[k])));
                        }
                        row
                    })
                    .collect();
                table(ui, "info_react", if envelope { &["Reaction", "Max", "Min"] } else { &["Reaction", "Value"] }, &rows);
            }
        }
        Picked::Frame(f) => {
            let (Some(a), Some(b)) = (max.frames.get(&f), min.frames.get(&f)) else {
                ui.label(RichText::new("No results for this frame.").weak());
                return;
            };
            let rows: Vec<Vec<String>> = (0..6)
                .map(|c| {
                    let q = if c < 3 { Quantity::Force } else { Quantity::Moment };
                    let hi = a.forces.iter().map(|v| v[c]).fold(f64::NEG_INFINITY, f64::max);
                    let lo = b.forces.iter().map(|v| v[c]).fold(f64::INFINITY, f64::min);
                    let (i, j) = (a.forces.first().map_or(0.0, |v| v[c]), a.forces.last().map_or(0.0, |v| v[c]));
                    vec![format!("{} ({})", crate::terms::forces(&s.model)[c], q.label(&u)), num(q, i), num(q, j), num(q, hi), num(q, lo)]
                })
                .collect();
            table(ui, "info_forces", &["Force", "End i", "End j", "Max", "Min"], &rows);
        }
        Picked::Area(a) => {
            let Some(r) = max.areas.get(&a) else {
                ui.label(RichText::new("No results for this area.").weak());
                return;
            };
            let mean = |r: &keystone_solver::AreaResult, c: usize| r.forces.iter().map(|f| f[c]).sum::<f64>() / r.forces.len().max(1) as f64;
            let rows: Vec<Vec<String>> = (0..8)
                .map(|c| {
                    let (q, unit) = crate::viewport::resultant_unit(&u, c);
                    let mut row = vec![format!("{} ({unit})", keystone_solver::elements::shell::RESULTANT_LABELS[c]), num(q, mean(r, c))];
                    if envelope {
                        row.push(num(q, min.areas.get(&a).map_or(0.0, |m| mean(m, c))));
                    }
                    row
                })
                .collect();
            table(ui, "info_area", if envelope { &["At centre", "Max", "Min"] } else { &["At centre", "Value"] }, &rows);
        }
    }
}

impl InfoPopup {
    pub fn show(&mut self, ctx: &Context, app_state: &mut State) {
        let s = app_state;
        let Some(target) = self.target else { return };
        let Some(heading) = title(&s.model, target) else {
            self.target = None;
            return;
        };
        if self.pattern.is_none_or(|p| !s.model.patterns.contains(p)) {
            self.pattern = s.display.loads.or_else(|| s.model.patterns.first_id());
        }
        let mut open = true;
        crate::util::dialog_placed(ctx, "Object information")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos(self.pos + egui::vec2(12.0, 12.0))
            .min_width(320.0)
            .show(ctx, |ui| {
                ui.label(RichText::new(&heading).strong().size(15.0));
                ui.horizontal(|ui| {
                    for (tab, label) in [(InfoTab::Geometry, "Geometry"), (InfoTab::Assignments, "Assignments"), (InfoTab::Loads, "Loads"), (InfoTab::Results, "Results"), (InfoTab::Design, "Design")] {
                        ui.selectable_value(&mut self.tab, tab, label);
                    }
                });
                ui.separator();
                match self.tab {
                    InfoTab::Geometry => grid(ui, "info_geometry", &geometry(s, target)),
                    InfoTab::Assignments => grid(ui, "info_assign", &assignments(s, target)),
                    InfoTab::Loads => {
                        ui.horizontal(|ui| {
                            ui.label("Pattern");
                            crate::widgets::pick(ui, "info_pattern", &mut self.pattern, &s.model.patterns);
                        });
                        match self.pattern {
                            Some(p) => {
                                let rows = loads(s, target, p);
                                if rows.is_empty() {
                                    ui.label(RichText::new("No loads on this object in this pattern.").weak());
                                } else {
                                    grid(ui, "info_loads", &rows);
                                }
                            }
                            None => {
                                ui.label(RichText::new("No load patterns defined.").weak());
                            }
                        }
                    }
                    InfoTab::Results => match (&s.results, first_source(s)) {
                        (Some(res), Some(src)) => {
                            ui.label(RichText::new(format!("Results for {}", s.model.source_name(src))).weak());
                            match res.envelope(src) {
                                Some((max, min)) => results_table(ui, s, target, max, min),
                                None => {
                                    ui.label(RichText::new("No results for this object.").weak());
                                }
                            }
                        }
                        (Some(_), None) => {
                            ui.label(RichText::new("No static results to show.").weak());
                        }
                        _ => {
                            ui.label(RichText::new("Run the analysis to see results.").weak());
                        }
                    },
                    InfoTab::Design => crate::design::info_tab(ui, s, target),
                }
            });
        if !open {
            self.target = None;
        }
    }
}

/// The context menu for a right-click on empty space.
pub fn context_menu(ctx: &Context, app: &mut KeystoneApp) {
    let Some((pos, opened)) = app.info.menu else { return };
    let frame = ctx.cumulative_frame_nr();
    let mut area = egui::Area::new(egui::Id::unique("model_context_menu")).order(egui::Order::Foreground).fixed_pos(pos);
    if let Some(r) = crate::util::workspace(ctx) {
        area = area.constrain_to(r);
    }
    let resp = area.show(ctx, |ui| {
        egui::containers::menu::menu_style(ui.style_mut());
        egui::Frame::menu(ui.style()).show(ui, |ui| {
            ui.set_min_width(180.0);
            entries(ui, app, CONTEXT);
        });
    });
    let rect = resp.response.rect;
    let (pressed, released, at) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.any_released(), i.pointer.interact_pos()));
    let inside = at.is_some_and(|p| rect.contains(p));
    let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    if frame > opened && ((pressed && !inside) || (released && inside) || escape) {
        app.info.menu = None;
    }
}
