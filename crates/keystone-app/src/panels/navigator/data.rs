//! The Data tab: the tree rows and their context menus.

use super::*;

pub(crate) fn data_tab(ui: &mut Ui, app: &mut KeystoneApp, nav: &mut Navigator) {
    ui.label(RichText::new(&app.state.model.title).strong());
    // Right to left, so the search field takes exactly the width that is left.
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 22.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let follow = named(ui.selectable_label(nav.follow, "Follow"), "Follow selection", nav.follow);
        if follow.on_hover_text("Follow selection: zoom the active window to objects picked in the tree").clicked() {
            nav.follow = !nav.follow;
        }
        let clear = ui.add_enabled(!nav.search.is_empty(), egui::Button::new("x").small());
        if named(clear, "Clear the search", false).on_hover_text("Clear the search").clicked() {
            nav.search.clear();
        }
        let edit = egui::TextEdit::singleline(&mut nav.search).hint_text("Search by name…").desired_width(ui.available_width());
        ui.add(edit).on_hover_text("Show only objects whose name contains this text");
    });
    ui.add_space(2.0);

    nav.refresh(&app.state.model, app.state.model_rev);
    if let Some(item) = nav.reveal.take() {
        nav.scroll_to = nav.row_of(item);
    }
    let rows = std::mem::take(&mut nav.rows);
    let mut actions = Vec::new();
    let mut area = egui::ScrollArea::vertical().id_salt("nav_tree").auto_shrink([false, false]);
    if let Some(k) = nav.scroll_to.take() {
        // Whole rows, with the target about 40 % down the visible part.
        let above = (ui.available_height() * 0.4 / ROW_HEIGHT).floor();
        area = area.vertical_scroll_offset((k as f32 - above).max(0.0) * ROW_HEIGHT);
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        area.show_rows(ui, ROW_HEIGHT, rows.len(), |ui, range| {
            for k in range {
                row_ui(ui, &app.state, nav, &rows[k], k, &mut actions);
            }
        });
    });
    nav.rows = rows;
    let ctx = ui.ctx().clone();
    for a in actions {
        apply(app, nav, a, &ctx);
    }
}

fn is_selected(state: &State, nav: &Navigator, item: Item) -> bool {
    let s = &state.selection;
    match item {
        Item::Joint(id) => s.joints.contains(&id),
        Item::Frame(id) => s.frames.contains(&id),
        Item::Area(id) => s.areas.contains(&id),
        Item::LoadArea(id) => s.load_areas.contains(&id),
        Item::Opening(id) => s.openings.contains(&id),
        Item::Section(id) => state.active_section == Some(id) || nav.current == Some(item),
        Item::ShellSection(id) => state.active_shell_section == Some(id) || nav.current == Some(item),
        Item::Pattern(id) => state.display.loads == Some(id) || nav.current == Some(item),
        Item::MemberSet(id) => {
            nav.current == Some(item)
                || state.model.member_sets.get(id).is_some_and(|x| !x.frames.is_empty() && x.frames.iter().all(|f| s.frames.contains(f)))
        }
        _ => nav.current == Some(item),
    }
}

fn is_hidden(state: &State, item: Item) -> bool {
    let (v, d) = (&state.visibility, &state.display);
    match item {
        Item::Joint(id) => !v.joint_visible(id),
        Item::Frame(id) => !d.show_frames || !v.frame_visible(id),
        Item::Area(id) => !d.show_areas || !v.area_visible(id),
        _ => false,
    }
}

/// Text, faint detail and accessible name of a row.
fn row_text(state: &State, row: &Row) -> (String, String, String) {
    let m = &state.model;
    let u = state.units();
    let len = |v: f64| format!("{} {}", u.format(Quantity::Length, v), u.length.label());
    match row.entry {
        Entry::Node(Node::Category(c)) => (c.label().into(), String::new(), format!("{} ({} classes)", c.label(), row.count)),
        Entry::Node(Node::Class(c)) if c.is_design_node() => {
            let n = design_count(state, c, row.count as usize);
            (c.label().into(), n.to_string(), format!("{} ({n})", c.label()))
        }
        Entry::Node(Node::Class(c)) => (c.label().into(), row.count.to_string(), format!("{} ({})", c.label(), row.count)),
        Entry::Node(Node::Level(k)) => {
            let text = format!("Z = {}", len(k as f64 / 1000.0));
            (text.clone(), row.count.to_string(), format!("Joints at {text} ({})", row.count))
        }
        Entry::Node(Node::FramesOf(s)) => {
            let name = m.sections.get(s).map_or("(missing section)", |x| x.name.as_str());
            (name.into(), row.count.to_string(), format!("Frames with {name} ({})", row.count))
        }
        Entry::Node(Node::AreasOf(s)) => {
            let name = m.shell_sections.get(s).map_or("(missing section)", |x| x.name.as_str());
            (name.into(), row.count.to_string(), format!("Areas with {name} ({})", row.count))
        }
        Entry::Node(Node::SupportsOf(k)) => {
            let name = support_label(k);
            (name.clone(), row.count.to_string(), format!("Supports {name} ({})", row.count))
        }
        Entry::Node(Node::ReleasesOf(k)) => {
            let name = release_label(k, crate::state::axis_naming(m));
            (name.clone(), row.count.to_string(), format!("Frames released {name} ({})", row.count))
        }
        Entry::Node(Node::LoadsOf(p)) => {
            let name = m.patterns.get(p).map_or("(missing pattern)", |x| x.name.as_str()).to_string();
            (name.clone(), row.count.to_string(), format!("Objects loaded in {name} ({})", row.count))
        }
        Entry::Item(item) => {
            let name = item.name(m).unwrap_or("?").to_string();
            let detail = match item {
                // Under "Loads by pattern": the number of loads on the object.
                Item::Joint(_) | Item::Frame(_) | Item::Area(_) if row.count > 0 => Some(plural(row.count, "load")),
                Item::Joint(id) => m.joints.get(id).map(|j| {
                    let p = j.position;
                    let f = |v: f64| u.format(Quantity::Length, v);
                    format!("({}, {}, {})", f(p[0]), f(p[1]), f(p[2]))
                }),
                Item::Frame(id) => m.frames.contains(id).then(|| format!("L = {}", len(m.frame_length(id)))),
                Item::Area(id) => m.areas.contains(id).then(|| {
                    let a = m.area_size(id);
                    format!("A = {} {}", u.format(Quantity::Area, a), Quantity::Area.label(&u))
                }),
                Item::Opening(id) => m.opening_points(id).filter(|p| p.len() >= 3).map(|p| {
                    let a = keystone_core::polygon_area(&p);
                    format!("A = {} {}, {}", u.format(Quantity::Area, a), Quantity::Area.label(&u), plural(row.count, "area"))
                }),
                Item::Material(id) => m.materials.get(id).map(|x| x.kind.label().to_string()),
                Item::Section(_) => Some(plural(row.count, "frame")),
                Item::ShellSection(_) => Some(plural(row.count, "area")),
                Item::SupportType(id) => m.support_types.get(id).map(|t| format!("{}, {}", plural(row.count, "joint"), t.summary())),
                Item::ReleaseType(id) => m.release_types.get(id).map(|t| format!("{}, {}", plural(row.count, "frame"), t.summary())),
                Item::Diaphragm(_) => Some(plural(row.count, "joint")),
                Item::Constraint(id) => m.constraints.get(id).map(|c| format!("{}, {}", keystone_core::ConstraintKind::NAMES[c.kind.index()], plural(row.count, "joint"))),
                Item::Pattern(id) => m.patterns.get(id).map(|p| format!("{}, {}", p.kind.label(), plural(row.count, "load"))),
                Item::Case(id) => m.cases.get(id).map(|c| c.type_label().to_string()),
                Item::Combo(id) => m.combos.get(id).map(|c| c.kind.label().to_string()),
                Item::Spectrum(id) => m.spectra.get(id).map(|f| f.kind.label().to_string()),
                Item::TimeFunction(id) => m.time_functions.get(id).map(|f| f.kind.label().to_string()),
                Item::Group(id) => m.groups.get(id).map(|g| {
                    let flags = crate::dialogs::groups::group_flags(g.locked, state.session.current_group() == Some(id));
                    if flags.is_empty() { g.objects.summary() } else { format!("{}, {flags}", g.objects.summary()) }
                }),
                Item::SavedSelection(id) => m.selection_rules.get(id).map(|r| r.describe(m)),
                Item::MemberSet(id) => Some(match m.member_set_layout(id) {
                    Ok(l) => format!("{}, L = {}", plural(row.count, "frame"), len(l.length)),
                    Err(_) => format!("{}, not continuous", plural(row.count, "frame")),
                }),
                Item::LoadArea(id) => m.load_areas.get(id).map(|a| format!("{}, {}", a.distribution.label(), plural(row.count, "load"))),
                Item::FreeLoad(k) => m.free_loads.get(k).map(|l| format!("{}: {}", m.patterns.name_of(l.pattern), crate::dialogs::free_loads::summary(l, &u))),
                Item::JointPattern(id) => m.joint_patterns.get(id).map(|p| {
                    let f = p.formula.map_or("0".to_string(), |f| f.describe());
                    format!("{f}; {} own, {}", plural(p.values.len() as u32, "joint value"), plural(row.count, "load"))
                }),
                Item::Seismic | Item::Wind => Some(format!("generated: {}", plural(row.count, "pattern"))),
                Item::Storey(id) => m.storeys.get(id).map(|s| format!("Z = {}, h = {}", len(s.elevation), len(s.height))),
                Item::SectionCut(id) => m.section_cuts.get(id).map(|c| match c.definition {
                    keystone_core::CutDefinition::Group { group, .. } => format!("by group {}", m.groups.name_of(group)),
                    keystone_core::CutDefinition::Plane { .. } => "by plane".to_string(),
                }),
                Item::ResultLine(id) => m.result_lines.get(id).map(|l| format!("{}, L = {}", l.quantity.label(), len(l.length()))),
            };
            let label = format!("{} {name}", item.noun());
            (name, detail.unwrap_or_default(), label)
        }
    }
}

pub(crate) fn plural(n: u32, noun: &str) -> String {
    if n == 1 { format!("1 {noun}") } else { format!("{n} {noun}s") }
}

fn row_ui(ui: &mut Ui, state: &State, nav: &Navigator, row: &Row, index: usize, actions: &mut Vec<Action>) {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), ROW_HEIGHT));
    let resp = ui.interact(rect, egui::Id::unique(("nav_row", row.entry)), Sense::click());
    let visuals = ui.visuals().clone();
    let (text, detail, label) = row_text(state, row);
    let selected = match row.entry {
        Entry::Item(item) => is_selected(state, nav, item),
        Entry::Node(_) => false,
    };
    let hidden = matches!(row.entry, Entry::Item(item) if is_hidden(state, item));
    resp.widget_info(|| WidgetInfo::selected(Role::TreeItem, true, selected, &label));
    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        if selected {
            painter.rect_filled(rect, CornerRadius::same(2), visuals.selection.bg_fill);
        } else if resp.hovered() || resp.context_menu_opened() {
            painter.rect_filled(rect, CornerRadius::same(2), visuals.widgets.hovered.weak_bg_fill);
        }
        if resp.context_menu_opened() {
            painter.rect_stroke(rect.shrink(0.5), CornerRadius::same(2), visuals.selection.stroke, egui::StrokeKind::Inside);
        }
        let fg = if selected {
            visuals.selection.stroke.color
        } else if hidden {
            visuals.weak_text_color()
        } else {
            visuals.text_color()
        };
        let mut x = rect.left() + 4.0 + row.depth as f32 * INDENT;
        let cy = rect.center().y;
        let leaf_node = matches!(row.entry, Entry::Node(Node::Class(c)) if c.is_design_node());
        if let (Entry::Node(node), false) = (row.entry, leaf_node) {
            let open = !nav.search.trim().is_empty() || nav.expanded.contains(&node);
            let c = pos2(x + 4.0, cy);
            let pts = if open {
                vec![c + vec2(-4.0, -2.0), c + vec2(4.0, -2.0), c + vec2(0.0, 3.0)]
            } else {
                vec![c + vec2(-2.0, -4.0), c + vec2(3.0, 0.0), c + vec2(-2.0, 4.0)]
            };
            painter.add(egui::Shape::convex_polygon(pts, visuals.weak_text_color(), Stroke::NONE));
            x += 13.0;
        } else {
            x += 13.0;
        }
        if let Entry::Item(Item::Group(id)) = row.entry {
            if let Some(g) = state.model.groups.get(id) {
                let r = Rect::from_center_size(pos2(x + 5.0, cy), Vec2::splat(10.0));
                painter.rect_filled(r, CornerRadius::same(2), Color32::from_rgb(g.color[0], g.color[1], g.color[2]));
                x += 14.0;
            }
        }
        if let Entry::Node(Node::Class(c)) = row.entry {
            let mut style = IconStyle::from_visuals(&visuals);
            if selected {
                style.fg = fg;
            }
            paint_icon(&painter, Rect::from_center_size(pos2(x + 8.0, cy), Vec2::splat(15.0)), c.icon(), &style);
            x += 20.0;
        }
        let font = FontId::proportional(12.5);
        let strong = matches!(row.entry, Entry::Node(Node::Category(_)));
        let name_color = if strong { visuals.strong_text_color() } else { fg };
        let is_node = matches!(row.entry, Entry::Node(_));
        // Room for the scroll bar.
        let right = rect.right() - 12.0;
        let count_w = if is_node && !detail.is_empty() {
            let g = painter.layout_no_wrap(detail.clone(), FontId::proportional(11.0), visuals.weak_text_color());
            let w = g.size().x;
            painter.galley(pos2(right - w, cy - g.size().y / 2.0), g, visuals.weak_text_color());
            w + 8.0
        } else {
            0.0
        };
        let clip = Rect::from_min_max(pos2(x, rect.top()), pos2(right - count_w, rect.bottom()));
        let p = painter.with_clip_rect(clip);
        let g = p.layout_no_wrap(text, font, name_color);
        let name_w = g.size().x;
        p.galley(pos2(x, cy - g.size().y / 2.0), g, name_color);
        if !is_node && !detail.is_empty() {
            let dc = if selected { fg.gamma_multiply(0.75) } else { visuals.weak_text_color() };
            p.text(pos2(x + name_w + 8.0, cy), Align2::LEFT_CENTER, detail, FontId::proportional(11.0), dc);
        }
        if hidden {
            p.text(pos2(right - count_w, cy), Align2::RIGHT_CENTER, "hidden", FontId::proportional(10.5), visuals.weak_text_color());
        }
    }
    if resp.double_clicked() {
        actions.push(Action::Double(row.entry));
    } else if resp.clicked() {
        match row.entry {
            Entry::Node(Node::Class(c)) if c.is_design_node() => actions.push(Action::Design(DesignCommand::Select, row.entry)),
            Entry::Node(n) => actions.push(Action::Toggle(n)),
            Entry::Item(_) => actions.push(Action::Click(index, ui.input(|i| i.modifiers))),
        }
    }
    resp.context_menu(|ui| context_menu(ui, state, row.entry, actions));
}

/// The frames a design or member set entry stands for.
pub(crate) fn entry_frames(state: &State, entry: Entry) -> BTreeSet<FrameId> {
    match entry {
        Entry::Node(Node::Class(c)) if c.is_design_node() => design_frames(state, c),
        _ => objects(&state.model, entry).frames,
    }
}

/// The right-click menu of a design node.
fn design_menu(ui: &mut Ui, state: &State, class: Class, actions: &mut Vec<Action>) {
    use crate::design::DesignKind;
    ui.set_min_width(210.0);
    let entry = Entry::Node(Node::Class(class));
    let frames = entry_frames(state, entry);
    let n = frames.len();
    let mut item = |ui: &mut Ui, enabled: bool, text: &str, tip: &str, cmd: Action| {
        if ui.add_enabled(enabled, egui::Button::new(text)).on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
            actions.push(cmd);
            ui.close();
        }
    };
    item(ui, n > 0, "Select these frames", "Select the frames of this node in the model windows", Action::Design(DesignCommand::Select, entry));
    item(ui, n > 0, "Zoom to these", "Zoom the active window to these frames", Action::Menu(MenuCommand::ZoomTo, entry));
    item(ui, n > 0, "Show only these", "Hide every other object in the model windows", Action::Menu(MenuCommand::ShowOnly, entry));
    ui.separator();
    let kinds: &[DesignKind] = match class {
        Class::SteelDesign => &[DesignKind::Steel],
        Class::ConcreteDesign => &[DesignKind::Concrete],
        _ => &[DesignKind::Steel, DesignKind::Concrete],
    };
    for &k in kinds {
        let text = format!("{} preferences…", k.title());
        item(ui, true, &text, "Design code and default member parameters", Action::Design(DesignCommand::Preferences(k), entry));
    }
    item(ui, n > 0, "Overwrites…", "Select these frames and edit their design overwrites in the properties panel", Action::Design(DesignCommand::Overwrites, entry));
    let sheet = frames.iter().any(|&f| crate::design::row_of(state, f).is_some());
    item(ui, sheet, "Check sheet…", "Calculation record of the frame with the largest ratio (run the design first)", Action::Design(DesignCommand::CheckSheet, entry));
    ui.separator();
    for &k in kinds {
        let text = format!("Start {} design", k.noun());
        item(ui, state.design.busy_with().is_none(), &text, "Check every member (runs the analysis first when needed)", Action::Design(DesignCommand::Start(k), entry));
    }
}

/// Entries of the right-click menu of a tree row.
fn context_menu(ui: &mut Ui, state: &State, entry: Entry, actions: &mut Vec<Action>) {
    if let Entry::Node(Node::Class(c)) = entry {
        if c.is_design_node() {
            design_menu(ui, state, c, actions);
            return;
        }
    }
    ui.set_min_width(190.0);
    let m = &state.model;
    let class = entry.class();
    let category = matches!(entry, Entry::Node(Node::Category(_)));
    let geometry = class.is_some_and(Class::is_geometry);
    let objs = objects(m, entry);
    let kind = kind_objects(m, entry);
    let mut item = |ui: &mut Ui, enabled: bool, text: &str, tip: &str, cmd: MenuCommand| {
        if ui.add_enabled(enabled, egui::Button::new(text)).on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
            actions.push(Action::Menu(cmd, entry));
            ui.close();
        }
    };
    let new_tip = if geometry { "Start drawing new objects of this kind" } else { "Open the define window to add an item" };
    item(ui, !category, "New…", new_tip, MenuCommand::New);
    let edit_tip = match class {
        _ if geometry => "Select these objects and edit them in the inspector",
        Some(c) if c.is_generated() => "Open the generator window: generated loads change only there",
        _ => "Open the define window at this item",
    };
    item(ui, !category, "Edit…", edit_tip, MenuCommand::Edit);
    let (del_text, del_ok, del_tip) = match entry {
        Entry::Node(Node::Class(c)) if c.is_protected() => ("Delete unused", true, "Delete the items that nothing uses"),
        Entry::Node(Node::Class(Class::Supports | Class::Releases | Class::Loads) | Node::SupportsOf(_) | Node::ReleasesOf(_) | Node::LoadsOf(_)) => {
            ("Delete", false, "Change supports, releases and loads through the Assign menu")
        }
        Entry::Node(Node::Class(c)) if !c.is_geometry() => ("Delete", false, "Delete single items from their own menu"),
        _ if category => ("Delete", false, "Delete objects from their class or group"),
        Entry::Item(i) if i.class().is_generated() => ("Remove generated loads", true, "Remove the definition with the patterns and cases it generated (can be undone)"),
        Entry::Item(i) if in_use(m, i) => ("Delete", false, "In use: assign something else first"),
        _ if geometry => ("Delete", count(&objs) > 0, "Delete these objects (can be undone)"),
        _ => ("Delete", true, "Delete this item (can be undone)"),
    };
    item(ui, del_ok, del_text, del_tip, MenuCommand::Delete);
    ui.separator();
    item(ui, count(&kind) > 0, "Select all of this kind", "Select the objects of this kind (properties: the objects that use them)", MenuCommand::SelectKind);
    item(ui, count(&objs) > 0, "Zoom to these", "Zoom the active window to these objects", MenuCommand::ZoomTo);
    ui.separator();
    item(ui, count(&objs) > 0, "Show only these", "Hide every other object in the model windows", MenuCommand::ShowOnly);
    item(ui, count(&objs) > 0, "Hide these", "Hide these objects in the model windows", MenuCommand::Hide);
    item(ui, !state.visibility.is_empty(), "Show all", "Show every hidden object again", MenuCommand::ShowAll);
    if matches!(entry, Entry::Item(Item::Group(_)) | Entry::Node(Node::Class(Class::Groups))) {
        ui.separator();
        item(ui, true, "Groups table", "Edit the names, colours and members of the groups in the table editor", MenuCommand::Table);
        let by_group = state.display.color_mode == ColorMode::Group;
        item(ui, !by_group, "Colour by group", "Colour every object in the colour of its group (Display tab: which groups)", MenuCommand::ColourByGroup);
        if let Entry::Item(Item::Group(id)) = entry {
            item(ui, true, "Assign by clicking", "Click objects in the model windows to add them to this group (Shift-click removes, Esc ends)", MenuCommand::GroupBrush);
            let locked = state.model.groups.get(id).is_some_and(|g| g.locked);
            let (text, tip) = if locked {
                ("Unlock", "Allow edits of the group's objects again")
            } else {
                ("Lock", "Protect the group's objects: commands that would move, change or delete them are refused")
            };
            item(ui, true, text, tip, MenuCommand::ToggleLock);
            let current = state.session.current_group() == Some(id);
            let (text, tip) = if current {
                ("Stop being the current group", "New drawn objects join no group")
            } else {
                ("Make current group", "New joints, frames, areas and floor load areas drawn from now on join this group")
            };
            item(ui, true, text, tip, MenuCommand::ToggleCurrent);
        }
    }
    if matches!(entry, Entry::Item(Item::MemberSet(_)) | Entry::Node(Node::Class(Class::MemberSets))) {
        ui.separator();
        let frames = entry_frames(state, entry);
        let sheet = frames.iter().any(|&f| crate::design::row_of(state, f).is_some());
        if ui.add_enabled(!frames.is_empty(), egui::Button::new("Overwrites…")).on_hover_text("Select the frames and edit their design overwrites (a set uses those of its first frame with one)").clicked() {
            actions.push(Action::Design(DesignCommand::Overwrites, entry));
            ui.close();
        }
        if ui.add_enabled(sheet, egui::Button::new("Check sheet…")).on_hover_text("Calculation record of the set (run the design first)").on_disabled_hover_text("Run the design first").clicked() {
            actions.push(Action::Design(DesignCommand::CheckSheet, entry));
            ui.close();
        }
    }
}
