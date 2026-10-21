//! The command search (Ctrl+K or Ctrl+Shift+P; Help › Search commands…):
//! one search box over the workspace that finds every command of the
//! command table by its label or menu path, the windows that are open and
//! the recent models. Each result shows its menu path and shortcut;
//! disabled commands are greyed with the reason. Up/Down move, Enter runs,
//! Esc or a click outside closes. Commands run from here are remembered
//! (per user) and listed first next time.

pub mod matching;

use crate::app::KeystoneApp;
use crate::layout::commands::{COMMANDS, Cmd, Command, command};
use crate::layout::menus::{Entry as MenuEntry, MENUS};
use crate::state::State;
use eframe::egui::{self, Align2, Color32, Id, Key, Modifiers, Sense, text::LayoutJob};
use matching::Entry;
use std::collections::HashMap;
use std::path::PathBuf;

/// Titles of the windows the search can bring to the front when they are open.
const WINDOW_TITLES: &[&str] = &[
    "About Keystone", "Analysis messages", "Analysis options", "Area edges", "Area loads", "Area mesh", "Area springs",
    "Background layers", "Check model", "Clipping", "Colours", "Combination wizard", "Coordinate systems", "Deflection check",
    "Design criteria and assumptions", "Diaphragms", "Dimensions", "Disconnect generated loads", "Earth and water pressure",
    "Find by label", "Floor load areas", "Frame loads", "Frame local axes", "Frame sections", "Free loads", "Grid systems",
    "Groups", "Guide lines", "History", "Insertion point", "Joint constraints", "Joint loads", "Joint local axes",
    "Joint patterns", "Keyboard shortcuts", "Line springs", "Live load reduction", "Load cases", "Load combinations",
    "Load patterns", "Materials", "Measure", "Model review", "Named property sets", "New from an existing model", "New model",
    "Notional loads", "Opening loads", "Optimise steel sections", "Parameters", "Pattern live loads", "Performance report",
    "Project information", "Project standards", "Property modifiers", "Releases", "Report", "Response spectrum functions",
    "Result lines", "Results tables", "Rule-based selection", "Saved views", "Section cuts", "Section lists", "Seismic loads",
    "Select by", "Set view angles", "Shell sections", "Snow loads", "Storey drift check", "Storey response", "Storeys (floors)",
    "Supports", "Time functions", "Time history plot", "Units and decimals", "Wind loads", "Work plane",
];

/// What a result does.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Command(Cmd),
    /// Brings an open window to the front.
    Window(&'static str),
    /// Makes a model window the active one.
    ModelWindow(usize),
    /// Opens a recent model.
    Recent(PathBuf),
}

/// One result: what the matcher sees and what is shown.
struct Item {
    entry: Entry,
    target: Target,
    /// Right-hand text: the shortcut, or what kind of result it is.
    tag: String,
    /// Why a disabled command cannot run now.
    reason: Option<String>,
}

#[derive(Default)]
pub struct CommandPalette {
    pub open: bool,
    pub query: String,
    selected: usize,
    /// The search box takes the keyboard focus on the next frame.
    focus: bool,
}

impl CommandPalette {
    pub fn show_palette(&mut self) {
        self.open = true;
        self.query.clear();
        self.selected = 0;
        self.focus = true;
    }
}

/// The menu path of every command ("Define", "Edit › Edit joints"), the
/// first menu it is in.
fn menu_paths() -> HashMap<Cmd, String> {
    fn walk(list: &[MenuEntry], path: &str, out: &mut HashMap<Cmd, String>) {
        for e in list {
            match e {
                MenuEntry::Cmd(c) => {
                    out.entry(*c).or_insert_with(|| path.to_string());
                }
                MenuEntry::Sub(title, sub) => walk(sub, &format!("{path} › {title}"), out),
                _ => {}
            }
        }
    }
    let mut out = HashMap::new();
    for (title, list) in MENUS {
        walk(list, title, &mut out);
    }
    out
}

/// The layer of the window titled `title` (made with `egui::Window::new(title)`,
/// whose id is the hash of the title as the window keeps it).
pub fn window_layer(title: &str) -> egui::LayerId {
    egui::LayerId::new(egui::Order::Middle, Id::unique(Some(std::borrow::Cow::Borrowed(title))))
}

/// The name a command is remembered by.
pub fn command_key(id: Cmd) -> String {
    format!("{id:?}")
}

/// Why `c` cannot run now (`None` when it can).
pub fn disabled_reason(c: &Command, s: &State) -> Option<String> {
    if c.is_planned() {
        return Some("Planned".into());
    }
    if c.is_enabled(s) {
        return None;
    }
    let t = format!("{} {}", c.label, c.tooltip).to_lowercase();
    let reason = if s.job.is_some() && (t.contains("analys") || t.contains("design")) {
        "wait for the analysis that is running"
    } else if t.contains("selected") || t.contains("selection") {
        if s.selection.is_empty() { "select the objects it works on first" } else { "select the kind of objects it works on" }
    } else if t.contains("result") || t.contains("ratio") || t.contains("design") || t.contains("storey") || t.contains("mode") {
        "run the analysis (and the design) first"
    } else {
        "not available now"
    };
    Some(reason.into())
}

fn items(app: &KeystoneApp, ctx: &egui::Context) -> Vec<Item> {
    let paths = menu_paths();
    let mut out = Vec::new();
    // Open windows first in the list order (they rank higher too).
    for &title in WINDOW_TITLES {
        let layer = window_layer(title);
        if ctx.memory(|m| m.areas().is_visible(&layer)) {
            out.push(Item {
                entry: Entry { label: title.to_string(), path: "Open window: bring to the front".into(), enabled: true, key: String::new(), boost: 10 },
                target: Target::Window(title),
                tag: "Window".into(),
                reason: None,
            });
        }
    }
    for c in COMMANDS {
        let reason = disabled_reason(c, &app.state);
        out.push(Item {
            entry: Entry { label: c.label.to_string(), path: paths.get(&c.id).cloned().unwrap_or_default(), enabled: reason.is_none(), key: command_key(c.id), boost: 0 },
            target: Target::Command(c.id),
            tag: c.shortcut.as_ref().map(|s| ctx.format_shortcut(s)).unwrap_or_default(),
            reason,
        });
    }
    if app.windows.len() > 1 {
        for k in 0..app.windows.len() {
            out.push(Item {
                entry: Entry { label: format!("Model window {}: {}", k + 1, app.windows.title(&app.state, k)), path: "Make it the active window".into(), enabled: k != app.windows.active, key: String::new(), boost: 0 },
                target: Target::ModelWindow(k),
                tag: "Window".into(),
                reason: (k == app.windows.active).then(|| "the active window".to_string()),
            });
        }
    }
    for r in crate::settings::recent::ordered(&app.settings.settings.recent) {
        let exists = r.exists();
        out.push(Item {
            entry: Entry { label: format!("Open {}", r.name), path: r.folder(), enabled: exists, key: String::new(), boost: 0 },
            target: Target::Recent(r.path.clone()),
            tag: "Recent model".into(),
            reason: (!exists).then(|| "the file is missing".to_string()),
        });
    }
    out
}

/// Shows the search when it is open and runs what is chosen.
pub fn show(ctx: &egui::Context, app: &mut KeystoneApp) {
    if !app.palette.open {
        return;
    }
    let all = items(app, ctx);
    let mut p = std::mem::take(&mut app.palette);
    let found = matching::rank(&all.iter().map(|i| i.entry.clone()).collect::<Vec<_>>(), &p.query, &app.settings.settings.palette_recent);
    // Keys before the text box sees them.
    let (down, up, enter) = ctx.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::ArrowDown), i.consume_key(Modifiers::NONE, Key::ArrowUp), i.consume_key(Modifiers::NONE, Key::Enter)));
    if !found.is_empty() {
        if down {
            p.selected = (p.selected + 1).min(found.len() - 1);
        }
        if up {
            p.selected = p.selected.saturating_sub(1);
        }
    }
    p.selected = p.selected.min(found.len().saturating_sub(1));
    let mut chosen = enter.then_some(p.selected).filter(|_| !found.is_empty());
    let c = crate::theme::colors_of(ctx);
    let id = Id::unique("command_palette");
    let area = egui::Modal::default_area(id).anchor(Align2::CENTER_TOP, [0.0, 72.0]);
    let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(egui::Margin::same(10)).corner_radius(8);
    let modal = egui::Modal::new(id).area(area).frame(frame).backdrop_color(Color32::from_black_alpha(70)).show(ctx, |ui| {
        ui.set_width(600.0);
        let before = p.query.clone();
        let edit = egui::TextEdit::singleline(&mut p.query)
            .id(Id::unique("command_palette_query"))
            .hint_text("Search commands, windows and recent models")
            .desired_width(f32::INFINITY)
            .font(egui::FontId::proportional(15.0))
            .margin(egui::vec2(8.0, 6.0));
        let r = ui.add(edit);
        if std::mem::take(&mut p.focus) {
            r.request_focus();
        }
        if p.query != before {
            p.selected = 0;
        }
        ui.add_space(6.0);
        if found.is_empty() {
            ui.add_space(8.0);
            crate::theme::hint(ui, "Nothing found. Try fewer letters, or a word from the menu the command is in.");
            ui.add_space(8.0);
        }
        egui::ScrollArea::vertical().max_height(420.0).auto_shrink([false, true]).show(ui, |ui| {
            for (row, &k) in found.iter().enumerate() {
                let it = &all[k];
                let selected = row == p.selected;
                let resp = result_row(ui, it, &p.query, selected, c);
                if selected && (down || up) {
                    resp.scroll_to_me(None);
                }
                if resp.clicked() {
                    chosen = Some(row);
                }
                if resp.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                    p.selected = row;
                }
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            crate::theme::hint(ui, format!("{} results  ·  Up/Down to move, Enter to run, Esc to close", found.len()));
        });
    });
    if modal.should_close() {
        p.open = false;
    }
    app.palette = p;
    if let Some(row) = chosen {
        let it = &all[found[row]];
        if let Some(reason) = &it.reason {
            app.state.status = format!("{}: {reason}", it.entry.label.trim_end_matches('…'));
            return;
        }
        app.palette.open = false;
        run(app, ctx, it.target.clone());
    }
}

/// One result row: label with the matched letters marked, the path under
/// it, the shortcut or kind at the right.
fn result_row(ui: &mut egui::Ui, it: &Item, query: &str, selected: bool, c: &crate::theme::Colors) -> egui::Response {
    let width = ui.available_width();
    let height = 38.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    let painter = ui.painter_at(rect);
    if selected {
        painter.rect_filled(rect, 4.0, c.accent_fill);
    } else if resp.hovered() {
        painter.rect_filled(rect, 4.0, c.control_hover);
    }
    let enabled = it.entry.enabled;
    let text = if enabled { c.text } else { c.text.gamma_multiply(0.5) };
    let mut job = LayoutJob::default();
    let body = egui::FontId::proportional(crate::theme::text::BODY);
    let marks = matching::highlights(&it.entry.label, query);
    let mut at = 0;
    let plain = egui::TextFormat { font_id: body.clone(), color: text, ..Default::default() };
    let mark = egui::TextFormat { font_id: body.clone(), color: if enabled { c.accent } else { text }, underline: egui::Stroke::new(1.0, c.accent.gamma_multiply(0.6)), ..Default::default() };
    for m in &marks {
        if m.start < at || m.end > it.entry.label.len() {
            continue;
        }
        job.append(&it.entry.label[at..m.start], 0.0, plain.clone());
        job.append(&it.entry.label[m.clone()], 0.0, mark.clone());
        at = m.end;
    }
    job.append(&it.entry.label[at..], 0.0, plain);
    let galley = ui.ctx().fonts_mut(|f| f.layout_job(job));
    let left = rect.left() + 10.0;
    painter.galley(egui::pos2(left, rect.top() + 4.0), galley, text);
    let mut sub = it.entry.path.clone();
    if let Some(r) = &it.reason {
        sub = if sub.is_empty() { capitalise(r) } else { format!("{sub}  ·  {}", capitalise(r)) };
    }
    let small = egui::FontId::proportional(crate::theme::text::SMALL);
    painter.text(egui::pos2(left, rect.bottom() - 4.0), Align2::LEFT_BOTTOM, sub, small.clone(), c.text.gamma_multiply(0.62));
    if !it.tag.is_empty() {
        let g = ui.ctx().fonts_mut(|f| f.layout_no_wrap(it.tag.clone(), small.clone(), c.text.gamma_multiply(0.8)));
        let size = g.size() + egui::vec2(10.0, 4.0);
        let key = egui::Rect::from_min_size(egui::pos2(rect.right() - 10.0 - size.x, rect.center().y - size.y / 2.0), size);
        painter.rect(key, 3.0, c.field, egui::Stroke::new(1.0, c.control_line), egui::StrokeKind::Inside);
        painter.galley(key.min + egui::vec2(5.0, 2.0), g, c.text);
    }
    let label = it.entry.label.clone();
    resp.widget_info(move || egui::WidgetInfo::labeled(egui::Role::Button, enabled, &label));
    resp
}

fn capitalise(s: &str) -> String {
    let mut ch = s.chars();
    match ch.next() {
        Some(f) => f.to_uppercase().collect::<String>() + ch.as_str(),
        None => String::new(),
    }
}

/// Runs a result.
fn run(app: &mut KeystoneApp, ctx: &egui::Context, target: Target) {
    match target {
        Target::Command(id) => {
            let c = command(id);
            app.settings.update(|s| s.used_command(&command_key(id)));
            if let Some(f) = c.execute {
                f(app, ctx);
            }
        }
        Target::Window(title) => {
            ctx.move_to_top(window_layer(title));
        }
        Target::ModelWindow(k) => app.windows.activate(&mut app.state, k),
        Target::Recent(path) => app.request(crate::app::Pending::OpenPath(path)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_a_menu_path() {
        let paths = menu_paths();
        for c in COMMANDS {
            assert!(paths.get(&c.id).is_some_and(|p| !p.is_empty()), "{:?}", c.id);
        }
        assert_eq!(paths[&Cmd::Disconnect], "Edit › Edit joints");
        assert_eq!(paths[&Cmd::LoadPatterns], "Define");
    }

    #[test]
    fn window_layer_is_the_layer_of_the_window() {
        let ctx = egui::Context::default();
        for _ in 0..2 {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                egui::Window::new("Materials").show(ui.ctx(), |ui| ui.label("x"));
            });
            out.textures_delta.clear();
        }
        assert!(ctx.memory(|m| m.areas().is_visible(&window_layer("Materials"))));
        assert!(!ctx.memory(|m| m.areas().is_visible(&window_layer("Groups"))));
    }

    #[test]
    fn window_titles_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for t in WINDOW_TITLES {
            assert!(seen.insert(t), "{t} twice");
        }
    }
}
