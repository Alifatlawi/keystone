//! The navigator: the left panel of the workbench, with four tabs.
//!
//! * **Data** — a searchable tree of every object class (joints by level,
//!   frames by section, areas by shell section, properties, load definitions
//!   and functions) and a Design branch (steel and concrete design, member
//!   sets, frames with overwrites, frames the code does not cover). Every node
//!   has a context menu (new, edit, delete, select, hide / show only, zoom;
//!   design nodes: preferences, overwrites, check sheet). Selection is shared with the model windows
//!   through `state.selection` in both directions: picking in a window
//!   highlights the matching tree entry and scrolls to it.
//! * **Display** — what the model windows draw and how objects are coloured.
//! * **Views** — the open model windows.
//! * **Results** — what result is shown, for which case, combination or mode.
//!
//! The tree is flattened into rows of equal height and drawn with
//! `ScrollArea::show_rows`, so only the visible rows cost anything; the rows
//! are rebuilt only when the model, the expanded nodes or the search change.

use crate::app::KeystoneApp;
use crate::dialogs::DefineItem;
use crate::layout::icons::{Icon, IconStyle, paint_icon};
use keystone_render::mesh_builder::{self, ObjectType};
use crate::state::*;
use crate::views::ObjectSet;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Modifiers, Rect, RichText, Role, Sense, Stroke, Ui, Vec2,
    WidgetInfo, pos2, vec2,
};
use keystone_core::*;
use crate::util::fmt_num;
use keystone_solver::elements::shell::RESULTANT_LABELS;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

mod commands;
mod data;
mod display;
mod objects;
mod results;
mod tree;
mod views;
pub use commands::*;
pub(crate) use data::*;
pub(crate) use display::*;
pub use objects::*;
pub(crate) use results::*;
pub use tree::*;
pub(crate) use views::*;

/// Height of one tree row.
pub(crate) const ROW_HEIGHT: f32 = 20.0;
/// Indentation per tree level.
const INDENT: f32 = 14.0;

/// The navigator tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Data,
    Display,
    Views,
    Results,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Data, Tab::Display, Tab::Views, Tab::Results];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Data => "Data",
            Tab::Display => "Display",
            Tab::Views => "Views",
            Tab::Results => "Results",
        }
    }

    /// Accessible name (kept apart from the menu titles and other tabs).
    pub fn accessible_label(self) -> String {
        format!("{} tab", self.label())
    }
}

/// Left-panel navigator state.
pub struct Navigator {
    pub tab: Tab,
    /// Text filter of the data tree.
    pub search: String,
    /// Zoom the active window to objects picked in the tree.
    pub follow: bool,
    expanded: HashSet<Node>,
    expand_rev: u64,
    rows: Vec<Row>,
    rows_key: Option<(u64, u64, String)>,
    /// The selection as of the end of the last frame (to detect picks in the windows).
    seen: Selection,
    /// Row to bring into view in the next frame.
    scroll_to: Option<usize>,
    /// Object to reveal once the rows are rebuilt.
    reveal: Option<Item>,
    /// Start of a Shift-click range.
    anchor: Option<Item>,
    /// Highlighted property row.
    current: Option<Item>,
    /// `State::generation` of the model the tree belongs to.
    generation: u64,
}

impl Default for Navigator {
    fn default() -> Self {
        Self {
            tab: Tab::Data,
            search: String::new(),
            follow: false,
            expanded: Category::ALL.iter().map(|&c| Node::Category(c)).collect(),
            expand_rev: 0,
            rows: Vec::new(),
            rows_key: None,
            seen: Selection::default(),
            scroll_to: None,
            reveal: None,
            anchor: None,
            current: None,
            generation: 0,
        }
    }
}

impl Navigator {
    /// True when `node` shows its children (ignoring the search).
    pub fn is_expanded(&self, node: Node) -> bool {
        self.expanded.contains(&node)
    }

    /// Opens or closes a folder.
    pub fn set_expanded(&mut self, node: Node, open: bool) {
        let changed = if open { self.expanded.insert(node) } else { self.expanded.remove(&node) };
        if changed {
            self.expand_rev += 1;
        }
    }

    /// The object whose row was last scrolled into view after a pick in a window.
    pub fn revealed(&self) -> Option<Item> {
        self.anchor
    }

    /// Visible rows (as entries) of the data tree, after the last frame.
    pub fn entries(&self) -> Vec<Entry> {
        self.rows.iter().map(|r| r.entry).collect()
    }

    fn refresh(&mut self, m: &Model, model_rev: u64) {
        let needle = self.search.trim().to_lowercase();
        let key = (model_rev, self.expand_rev, needle);
        if self.rows_key.as_ref() != Some(&key) {
            self.rows = build_tree(m, &self.expanded, &key.2);
            self.rows_key = Some(key);
        }
    }

    /// Starts afresh (folders, highlights) when a new model was loaded: ids
    /// of the old model mean nothing in the new one.
    fn sync_model(&mut self, state: &State) {
        if self.generation == state.generation {
            return;
        }
        *self = Self { tab: self.tab, follow: self.follow, expand_rev: self.expand_rev + 1, generation: state.generation, ..Self::default() };
        self.seen = state.selection.clone();
    }

    /// Notices selection changes made in the model windows and reveals the
    /// first newly selected object in the tree.
    fn track_selection(&mut self, state: &State) {
        self.sync_model(state);
        if state.selection == self.seen {
            return;
        }
        let s = &state.selection;
        let added = s
            .frames
            .iter()
            .find(|f| !self.seen.frames.contains(f))
            .map(|&f| Item::Frame(f))
            .or_else(|| s.areas.iter().find(|a| !self.seen.areas.contains(a)).map(|&a| Item::Area(a)))
            .or_else(|| s.joints.iter().find(|j| !self.seen.joints.contains(j)).map(|&j| Item::Joint(j)));
        if let Some(item) = added {
            self.open_path_to(&state.model, item);
            self.reveal = Some(item);
            self.anchor = Some(item);
        }
        self.seen = s.clone();
    }

    /// Expands the folders that contain `item`.
    fn open_path_to(&mut self, m: &Model, item: Item) {
        let class = item.class();
        let cat = Category::ALL.into_iter().find(|c| c.classes().contains(&class)).unwrap_or(Category::Structure);
        self.set_expanded(Node::Category(cat), true);
        self.set_expanded(Node::Class(class), true);
        let group = match item {
            Item::Joint(id) => m.joints.get(id).map(|j| Node::Level(level_key(j.position[2]))),
            Item::Frame(id) => m.frames.get(id).map(|f| Node::FramesOf(f.section)),
            Item::Area(id) => m.areas.get(id).map(|a| Node::AreasOf(a.section)),
            _ => None,
        };
        if let Some(g) = group {
            self.set_expanded(g, true);
        }
    }

    fn row_of(&self, item: Item) -> Option<usize> {
        self.rows.iter().position(|r| r.entry == Entry::Item(item))
    }
}

// ---------------------------------------------------------------------------------------------
// Panel
// ---------------------------------------------------------------------------------------------

/// Draws the navigator panel.
pub fn show(ui: &mut Ui, app: &mut KeystoneApp) {
    let mut nav = std::mem::take(&mut app.navigator);
    nav.track_selection(&app.state);
    tab_bar(ui, &mut nav);
    ui.add_space(4.0);
    match nav.tab {
        Tab::Data => data_tab(ui, app, &mut nav),
        Tab::Display => {
            egui::ScrollArea::vertical().id_salt("nav_display").auto_shrink([false, false]).show(ui, |ui| display_tab(ui, &mut app.state));
        }
        Tab::Views => {
            egui::ScrollArea::vertical().id_salt("nav_views").auto_shrink([false, false]).show(ui, |ui| views_tab(ui, app));
        }
        Tab::Results => {
            egui::ScrollArea::vertical().id_salt("nav_results").auto_shrink([false, false]).show(ui, |ui| results_tab(ui, app));
        }
    }
    if nav.seen != app.state.selection {
        nav.seen = app.state.selection.clone();
    }
    app.navigator = nav;
}

/// The four tabs as one segmented strip.
fn tab_bar(ui: &mut Ui, nav: &mut Navigator) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    let visuals = ui.visuals().clone();
    ui.painter().rect_filled(rect, CornerRadius::same(4), visuals.extreme_bg_color);
    let w = rect.width() / Tab::ALL.len() as f32;
    for (k, tab) in Tab::ALL.into_iter().enumerate() {
        let r = Rect::from_min_size(pos2(rect.left() + k as f32 * w, rect.top()), vec2(w, rect.height())).shrink(2.0);
        let resp = ui.interact(r, egui::Id::unique(("nav_tab", k)), Sense::click());
        let selected = nav.tab == tab;
        resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, selected, tab.accessible_label()));
        let (fill, text) = if selected {
            (visuals.selection.bg_fill, visuals.selection.stroke.color)
        } else if resp.hovered() {
            (visuals.widgets.hovered.weak_bg_fill, visuals.text_color())
        } else {
            (Color32::TRANSPARENT, visuals.weak_text_color())
        };
        ui.painter().rect_filled(r, CornerRadius::same(3), fill);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, tab.label(), FontId::proportional(12.5), text);
        if resp.clicked() {
            nav.tab = tab;
        }
    }
}

/// Gives a terse control ("<", "x") a descriptive accessible name.
fn named(resp: egui::Response, label: &str, selected: bool) -> egui::Response {
    let enabled = resp.enabled();
    resp.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, label));
    resp
}

/// A full-width selectable line with faint detail text on the right.
fn list_row(ui: &mut Ui, selected: bool, text: &str, detail: &str, indent: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, text));
    if ui.is_rect_visible(rect) {
        let visuals = ui.visuals();
        let painter = ui.painter_at(rect);
        if selected {
            painter.rect_filled(rect, CornerRadius::same(2), visuals.selection.bg_fill);
        } else if resp.hovered() {
            painter.rect_filled(rect, CornerRadius::same(2), visuals.widgets.hovered.weak_bg_fill);
        }
        let fg = if selected { visuals.selection.stroke.color } else { visuals.text_color() };
        let cy = rect.center().y;
        painter.text(pos2(rect.left() + 6.0 + indent, cy), Align2::LEFT_CENTER, text, FontId::proportional(12.5), fg);
        let dc = if selected { fg.gamma_multiply(0.75) } else { visuals.weak_text_color() };
        painter.text(pos2(rect.right() - 6.0, cy), Align2::RIGHT_CENTER, detail, FontId::proportional(11.0), dc);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slab() -> Model {
        templates::slab_building(2, 6.0, 2, 5.0, 2, 3.5, 2)
    }

    fn open_all(m: &Model) -> HashSet<Node> {
        let mut e: HashSet<Node> = Category::ALL.iter().map(|&c| Node::Category(c)).collect();
        for c in Category::ALL {
            for &k in c.classes() {
                e.insert(Node::Class(k));
            }
        }
        for g in class_groups(m, Class::Frames, "").into_iter().chain(class_groups(m, Class::Joints, "")).chain(class_groups(m, Class::Areas, "")) {
            e.insert(g.0.unwrap());
        }
        e
    }

    #[test]
    fn collapsed_tree_lists_categories_and_classes_with_counts() {
        let m = slab();
        let rows = build_tree(&m, &Navigator::default().expanded, "");
        let shown: Vec<Category> = Category::ALL.into_iter().filter(|c| c.is_shown(&m)).collect();
        assert!(!shown.contains(&Category::Organisation), "no groups or saved selections: no folder");
        let classes: usize = shown.iter().map(|c| c.classes().iter().filter(|k| k.is_shown(&m)).count()).sum();
        assert_eq!(rows.len(), shown.len() + classes);
        let frames = rows.iter().find(|r| r.entry == Entry::Node(Node::Class(Class::Frames))).unwrap();
        assert_eq!(frames.count as usize, m.frames.len());
        // A group brings the "Groups and selections" folder.
        let mut m = m;
        m.add_group("G1", &Default::default());
        let rows2 = build_tree(&m, &Navigator::default().expanded, "");
        assert_eq!(rows2.len(), rows.len() + 3);
        let groups = rows2.iter().find(|r| r.entry == Entry::Node(Node::Class(Class::Groups))).unwrap();
        assert_eq!(groups.count, 1);
    }

    #[test]
    fn expanded_tree_groups_frames_by_section_and_joints_by_level() {
        let m = slab();
        let rows = build_tree(&m, &open_all(&m), "");
        let leaves = |pred: fn(&Item) -> bool| rows.iter().filter(|r| matches!(r.entry, Entry::Item(i) if pred(&i))).count();
        assert_eq!(leaves(|i| matches!(i, Item::Frame(_))), m.frames.len());
        assert_eq!(leaves(|i| matches!(i, Item::Joint(_))), m.joints.len());
        assert_eq!(leaves(|i| matches!(i, Item::Area(_))), m.areas.len());
        // Three levels (Z = 0, 3.5, 7).
        assert_eq!(rows.iter().filter(|r| matches!(r.entry, Entry::Node(Node::Level(_)))).count(), 3);
        // Every frame sits right below the group of its section.
        let mut group = None;
        for r in &rows {
            match r.entry {
                Entry::Node(Node::FramesOf(s)) => group = Some(s),
                Entry::Item(Item::Frame(f)) => assert_eq!(Some(m.frames[f].section), group),
                _ => {}
            }
        }
    }

    #[test]
    fn search_keeps_matching_objects_and_opens_their_folders() {
        let m = slab();
        let name = m.sections.values().next().unwrap().name.clone();
        let rows = build_tree(&m, &HashSet::new(), &name.to_lowercase());
        assert!(rows.iter().any(|r| r.entry == Entry::Item(Item::Section(m.sections.find(&name).unwrap()))));
        // The frames of that section are listed through their group.
        let n = m.frames.values().filter(|f| m.sections.name_of(f.section) == name).count();
        assert!(n > 0);
        assert!(rows.iter().filter(|r| matches!(r.entry, Entry::Item(Item::Frame(_)))).count() >= n);
        assert!(build_tree(&m, &HashSet::new(), "no such name").is_empty());
    }

    #[test]
    fn large_classes_build_quickly() {
        let m = templates::slab_building(10, 6.0, 10, 5.0, 8, 3.5, 2);
        assert!(m.frames.len() > 2000 && m.areas.len() > 1000 && m.joints.len() > 1500, "{} {} {}", m.frames.len(), m.areas.len(), m.joints.len());
        let t = std::time::Instant::now();
        let rows = build_tree(&m, &open_all(&m), "");
        assert!(rows.len() > m.frames.len() + m.areas.len() + m.joints.len());
        assert!(t.elapsed().as_secs_f64() < 1.0, "tree build took {:?}", t.elapsed());
    }

    #[test]
    fn properties_stand_for_the_objects_that_use_them() {
        let m = slab();
        let conc = m.materials.find("CONC").unwrap();
        let o = objects(&m, Entry::Item(Item::Material(conc)));
        assert_eq!(o.areas.len(), m.areas.len());
        let sec = m.frames.values().next().unwrap().section;
        let o = objects(&m, Entry::Item(Item::Section(sec)));
        assert!(o.frames.iter().all(|&f| m.frames[f].section == sec) && !o.frames.is_empty());
        let d = m.diaphragms.first_id().unwrap();
        let o = objects(&m, Entry::Item(Item::Diaphragm(d)));
        assert!(!o.joints.is_empty() && o.frames.is_empty());
        // A frame leaf selects all frames as "its kind".
        let f = m.frames.first_id().unwrap();
        assert_eq!(kind_objects(&m, Entry::Item(Item::Frame(f))).frames.len(), m.frames.len());
    }

    /// Joint constraints in the navigator: one row per constraint with its
    /// joint count; the row stands for its joints; deleting keeps the joints.
    #[test]
    fn joint_constraints_in_the_navigator() {
        let mut m = slab();
        assert!(class_groups(&m, Class::Constraints, "").iter().all(|g| g.1.is_empty()));
        let c = m.constraints.insert(keystone_core::JointConstraint { name: "BODY1".into(), kind: keystone_core::ConstraintKind::default_of(0) });
        let joints: Vec<JointId> = m.joints.ids().take(3).collect();
        for &j in &joints {
            m.joints[j].constraints.push(c);
        }
        let rows: Vec<(Item, u32)> = class_groups(&m, Class::Constraints, "").into_iter().flat_map(|g| g.1).collect();
        assert_eq!(rows, vec![(Item::Constraint(c), 3)]);
        assert_eq!(Item::Constraint(c).name(&m), Some("BODY1"));
        assert_eq!(Class::Constraints.len(&m), 1);
        let o = objects(&m, Entry::Item(Item::Constraint(c)));
        assert_eq!(o.joints, joints.iter().copied().collect());
        assert!(class_groups(&m, Class::Constraints, "nothing").iter().all(|g| g.1.is_empty()), "search");
    }

    #[test]
    fn show_only_and_hide_and_show_all() {
        let mut s = State::new(slab());
        let sec = s.model.frames.values().next().unwrap().section;
        let keep = objects(&s.model, Entry::Node(Node::FramesOf(sec)));
        let rev = s.visibility.rev();
        show_only(&mut s, &keep);
        assert_ne!(s.visibility.rev(), rev);
        let (_, nf, na) = s.visibility.hidden_counts();
        assert_eq!(nf, s.model.frames.len() - keep.frames.len());
        assert_eq!(na, s.model.areas.len());
        // Joints of the kept frames stay visible.
        for &f in &keep.frames {
            assert!(s.visibility.joint_visible(s.model.frames[f].joint_i));
        }
        show_all(&mut s);
        assert!(s.visibility.is_empty());
        let areas = objects(&s.model, Entry::Node(Node::Class(Class::Areas)));
        hide(&mut s, &areas);
        let (_, nf, na) = s.visibility.hidden_counts();
        assert_eq!(na, s.model.areas.len());
        assert_eq!(nf, 0);
    }

    #[test]
    fn delete_respects_properties_in_use() {
        let mut app = KeystoneApp::new(None);
        app.state.replace_model(slab(), None);
        let mut nav = Navigator::default();
        let used = app.state.model.frames.values().next().unwrap().section;
        let n = app.state.model.sections.len();
        run(&mut app, &mut nav, MenuCommand::Delete, Entry::Item(Item::Section(used)));
        assert_eq!(app.state.model.sections.len(), n, "a section in use was deleted");
        assert!(app.state.status.contains("in use"));
        run(&mut app, &mut nav, MenuCommand::Delete, Entry::Node(Node::Class(Class::Sections)));
        assert!(app.state.model.sections.len() < n, "unused sections were kept");
        assert!(app.state.model.sections.values().count() > 0);
        let frames = app.state.model.frames.len();
        let first = app.state.model.frames.first_id().unwrap();
        run(&mut app, &mut nav, MenuCommand::Delete, Entry::Item(Item::Frame(first)));
        assert_eq!(app.state.model.frames.len(), frames - 1);
        app.state.undo();
        assert_eq!(app.state.model.frames.len(), frames);
    }

    #[test]
    fn edit_opens_the_define_window_at_the_item() {
        let mut app = KeystoneApp::new(None);
        app.state.replace_model(slab(), None);
        let mut nav = Navigator::default();
        let last = app.state.model.sections.ids().last().unwrap();
        run(&mut app, &mut nav, MenuCommand::Edit, Entry::Item(Item::Section(last)));
        assert!(app.dialogs.sections.open);
        run(&mut app, &mut nav, MenuCommand::New, Entry::Node(Node::Class(Class::Areas)));
        assert_eq!(app.state.tool, Tool::DrawArea);
        run(&mut app, &mut nav, MenuCommand::SelectKind, Entry::Node(Node::Class(Class::Joints)));
        assert_eq!(app.state.selection.joints.len(), app.state.model.joints.len());
    }

    #[test]
    fn a_new_model_resets_the_tree() {
        let mut s = State::new(slab());
        let mut nav = Navigator::default();
        nav.track_selection(&s);
        nav.set_expanded(Node::Class(Class::Frames), true);
        nav.set_expanded(Node::FramesOf(s.model.sections.first_id().unwrap()), true);
        nav.tab = Tab::Display;
        s.replace_model(templates::portal_frame_2d(1, 6.0, 1, 3.5), None);
        nav.track_selection(&s);
        assert!(!nav.is_expanded(Node::Class(Class::Frames)));
        assert!(nav.is_expanded(Node::Category(Category::Structure)));
        assert_eq!(nav.tab, Tab::Display);
    }

    #[test]
    fn picks_in_a_window_reveal_the_tree_entry() {
        let mut s = State::new(slab());
        let mut nav = Navigator::default();
        nav.track_selection(&s);
        let f = s.model.frames.ids().nth(5).unwrap();
        s.selection.frames.insert(f);
        nav.track_selection(&s);
        nav.refresh(&s.model, s.model_rev);
        assert_eq!(nav.reveal, Some(Item::Frame(f)));
        assert!(nav.row_of(Item::Frame(f)).is_some(), "the frame's folders were not opened");
        // Unchanged selection: nothing new to reveal.
        nav.reveal = None;
        nav.track_selection(&s);
        assert_eq!(nav.reveal, None);
    }

    /// The results tree (RFEM's results navigator): deformations, member
    /// forces named per the project's axis naming, supports with the base
    /// reactions table, surface forces, mode shapes, building results.
    #[test]
    fn results_tree_lists_the_result_types() {
        let mut m = slab();
        let r = keystone_solver::analyze(&m).unwrap();
        let texts = |rows: &[ResultRow]| rows.iter().map(|r| r.text.clone()).collect::<Vec<_>>();
        let rows = results_tree(&m, &r, false);
        let t = texts(&rows);
        for folder in ["Global deformations", "Members: internal forces", "Supports", "Surfaces: internal forces"] {
            assert!(rows.iter().any(|r| r.text == folder && r.target.is_none()), "missing folder {folder}: {t:?}");
        }
        assert!(!t.contains(&"Design".to_string()), "no design: no design folder");
        assert!(!t.contains(&"Building".to_string()), "no storeys or cuts: no building folder");
        // SAP names without project standards, in SAP order.
        let forces: Vec<(String, ResultTarget)> = rows.iter().filter_map(|r| match r.target {
            Some(t @ ResultTarget::Force(_)) => Some((r.text.clone(), t)),
            _ => None,
        }).collect();
        assert_eq!(forces.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["P", "V2", "V3", "T", "M2", "M3"]);
        assert_eq!(rows.iter().filter(|r| matches!(r.target, Some(ResultTarget::Shell(_)))).count(), RESULTANT_LABELS.len());
        assert_eq!(rows.iter().filter(|r| matches!(r.target, Some(ResultTarget::Deform(_)))).count(), 4);
        assert!(rows.iter().any(|r| r.target == Some(ResultTarget::Reactions)));
        assert!(rows.iter().any(|r| r.target == Some(ResultTarget::Table(crate::tables::schema::ResultTable::BaseReactions))));
        let modal = m.cases.iter().any(|(id, _)| r.modal(id).is_some());
        assert_eq!(t.contains(&"Mode shapes".to_string()), modal);
        // EN naming: N, Vy, Vz, MT, My, Mz (RFEM order) on the same components.
        m.standards = Some(keystone_core::ProjectStandards::for_region(keystone_core::Region::Eurocode));
        let rows = results_tree(&m, &r, true);
        let forces: Vec<(String, ResultTarget)> = rows.iter().filter_map(|r| match r.target {
            Some(t @ ResultTarget::Force(_)) => Some((r.text.clone(), t)),
            _ => None,
        }).collect();
        assert_eq!(forces.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["N", "Vy", "Vz", "MT", "My", "Mz"]);
        assert_eq!(forces[4].1, ResultTarget::Force(5), "My is SAP M3");
        assert_eq!(forces[1].1, ResultTarget::Force(2), "Vy is SAP V3");
        assert!(rows.iter().any(|r| r.text == "uZ" && r.target == Some(ResultTarget::Deform(DeformComponent::Z))));
        assert!(rows.iter().any(|r| r.target == Some(ResultTarget::Design)));
        // Storeys bring the building results.
        let mut s = State::new(m);
        s.session.generate_storeys(&keystone_core::StoreySource::GridZ, None).unwrap();
        let rows = results_tree(&s.model, &r, false);
        assert!(rows.iter().any(|r| r.target == Some(ResultTarget::StoreyPlot)));
    }

    /// Supports by type, member releases by type and loads by pattern, each
    /// standing for its objects.
    #[test]
    fn supports_releases_and_loads_by_type() {
        let mut m = templates::portal_frame_2d(2, 6.0, 1, 3.5);
        let base: Vec<JointId> = m.joints.iter().filter(|(_, j)| j.position[2] == 0.0).map(|(id, _)| id).collect();
        assert!(base.len() == 3);
        for &j in &base {
            m.joints[j].restraint = keystone_core::restraint::FIXED;
        }
        m.joints[base[0]].restraint = keystone_core::restraint::PINNED;
        let beam = m.frames.iter().find(|(_, f)| m.joints[f.joint_i].position[2] > 0.0 && m.joints[f.joint_j].position[2] > 0.0).map(|(id, _)| id).unwrap();
        m.frames[beam].releases = keystone_core::Releases::PINNED;
        let rows = build_tree(&m, &open_all_with_types(&m), "");
        let has = |e: Entry| rows.iter().any(|r| r.entry == e);
        assert!(has(Entry::Node(Node::Class(Class::Supports))));
        let fixed = support_key(&m.joints[base[1]]).unwrap();
        let pinned = support_key(&m.joints[base[0]]).unwrap();
        assert_eq!(support_label(fixed), "Fixed");
        assert_eq!(support_label(pinned), "Pinned");
        assert_eq!(objects(&m, Entry::Node(Node::SupportsOf(fixed))).joints.len(), 2);
        assert_eq!(objects(&m, Entry::Node(Node::SupportsOf(pinned))).joints.len(), 1);
        let rel = release_key(&m.frames[beam]);
        assert_eq!(release_label(rel, keystone_core::AxisNaming::Sap), "Pinned both ends (M2, M3)");
        assert_eq!(release_label(rel, keystone_core::AxisNaming::Eurocode), "Pinned both ends (Mz, My)");
        assert_eq!(objects(&m, Entry::Node(Node::ReleasesOf(rel))).frames, [beam].into());
        assert!(has(Entry::Node(Node::ReleasesOf(rel))));
        // Loads by pattern: the loaded objects with their number of loads.
        let p = m.frame_loads.first().map(|l| l.pattern).expect("the template has frame loads");
        assert!(has(Entry::Node(Node::LoadsOf(p))));
        let loaded = pattern_objects(&m, p);
        let n: u32 = loaded.iter().map(|x| x.1).sum();
        let expected = m.frame_loads.iter().filter(|l| l.pattern == p).count() + m.joint_loads.iter().filter(|l| l.pattern == p).count() + m.area_loads.iter().filter(|l| l.pattern == p).count();
        assert_eq!(n as usize, expected);
        assert_eq!(count(&objects(&m, Entry::Node(Node::LoadsOf(p)))), count(&objects(&m, Entry::Item(Item::Pattern(p)))));
        // Deleting from these views does nothing.
        let mut s = State::new(m);
        let joints = s.model.joints.len();
        delete(&mut s, Entry::Node(Node::SupportsOf(fixed)));
        delete(&mut s, Entry::Node(Node::Class(Class::Supports)));
        assert_eq!(s.model.joints.len(), joints);
    }

    fn open_all_with_types(m: &Model) -> HashSet<Node> {
        let mut e = open_all(m);
        for class in [Class::Supports, Class::Releases, Class::Loads] {
            e.extend(class_groups(m, class, "").into_iter().filter_map(|g| g.0));
        }
        e
    }

    #[test]
    fn building_and_load_definitions_appear_with_their_objects() {
        let mut s = State::new(slab());
        let plain = build_tree(&s.model, &open_all(&s.model), "");
        assert!(!plain.iter().any(|r| r.entry == Entry::Node(Node::Category(Category::Building))), "no storeys or cuts: no folder");
        assert!(!plain.iter().any(|r| r.entry == Entry::Node(Node::Class(Class::SeismicLoads))));
        // Storeys, a section cut, a floor load area and a seismic definition.
        s.session.generate_storeys(&keystone_core::StoreySource::GridZ, None).unwrap();
        s.session.add_section_cut(keystone_core::SectionCut::horizontal("BASE", 0.0)).unwrap();
        s.edit("Added load area", |m| {
            let js: Vec<JointId> = m.joints.ids().take(3).collect();
            m.load_areas.insert(keystone_core::LoadArea::new("LA1", js, Default::default(), Vec::new()));
        });
        s.edit("Seismic", |m| m.seismic = Some(keystone_core::loads::seismic::SeismicLoads::new(keystone_core::loads::seismic::SeismicCode::En1998_1(Default::default()))));
        let m = &s.model;
        let rows = build_tree(m, &open_all(m), "");
        let has = |e: Entry| rows.iter().any(|r| r.entry == e);
        assert!(has(Entry::Node(Node::Category(Category::Building))));
        let storeys = m.storeys_bottom_up();
        assert!(storeys.len() >= 2);
        for (id, _) in &storeys {
            assert!(has(Entry::Item(Item::Storey(*id))));
        }
        let cut = m.section_cuts.first_id().unwrap();
        assert!(has(Entry::Item(Item::SectionCut(cut))));
        let la = m.load_areas.first_id().unwrap();
        assert!(has(Entry::Item(Item::LoadArea(la))));
        assert!(has(Entry::Item(Item::Seismic)));
        assert!(!has(Entry::Node(Node::Class(Class::WindLoads))), "no wind loads: no class row");
        // A storey stands for its floor and the columns below it.
        let top = storeys.last().unwrap().0;
        let objs = objects(m, Entry::Item(Item::Storey(top)));
        assert!(!objs.frames.is_empty() && !objs.joints.is_empty());
        // Deleting from the tree goes through the session commands (undoable).
        let n = m.storeys.len();
        delete(&mut s, Entry::Item(Item::Storey(top)));
        assert_eq!(s.model.storeys.len(), n - 1);
        delete(&mut s, Entry::Item(Item::SectionCut(cut)));
        assert!(s.model.section_cuts.is_empty());
        delete(&mut s, Entry::Item(Item::LoadArea(la)));
        assert!(s.model.load_areas.is_empty());
        delete(&mut s, Entry::Item(Item::Seismic));
        assert!(s.model.seismic.is_none());
        s.undo();
        assert!(s.model.seismic.is_some());
    }
    #[test]
    fn openings_are_listed_selected_and_deleted() {
        let mut s = State::new(slab());
        assert!(!build_tree(&s.model, &open_all(&s.model), "").iter().any(|r| r.entry == Entry::Node(Node::Class(Class::Openings))));
        let a = s.model.areas.first_id().unwrap();
        let r = s.session.add_opening_in_areas(&[a].into(), keystone_session::openings::OpeningShape::Rectangle { width: 1.0, height: 1.0 }, [0.0, 0.0]);
        s.apply(r);
        let m = &s.model;
        let o = m.openings.first_id().unwrap();
        let rows = build_tree(m, &open_all(m), "");
        let row = rows.iter().find(|r| r.entry == Entry::Item(Item::Opening(o))).expect("the opening under Structure");
        assert_eq!(row.count, 1, "it cuts one area");
        assert_eq!(count(&objects(m, Entry::Node(Node::Class(Class::Openings)))), 1);
        assert_eq!(objects(m, Entry::Item(Item::Opening(o))).openings, [o].into());
        // A group holding the opening selects it.
        let g = s.session.create_group("HOLES", &keystone_core::groups::ObjectSet { openings: [o].into(), ..Default::default() });
        s.apply(g);
        let g = s.model.groups.first_id().unwrap();
        assert_eq!(objects(&s.model, Entry::Item(Item::Group(g))).openings, [o].into());
        delete(&mut s, Entry::Item(Item::Opening(o)));
        assert!(s.model.openings.is_empty() && s.model.groups[g].objects.is_empty());
        s.undo();
        assert!(s.model.openings.contains(o));
    }
}
