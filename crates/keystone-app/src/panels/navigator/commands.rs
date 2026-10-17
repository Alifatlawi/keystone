//! Context-menu and design commands of the data tree, and clicks on its rows.

use super::*;

/// Context-menu commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuCommand {
    New,
    Edit,
    Delete,
    SelectKind,
    ShowOnly,
    Hide,
    ShowAll,
    ZoomTo,
    /// Groups: open the groups table.
    Table,
    /// Groups: colour the model by group.
    ColourByGroup,
    /// A group: assign to it by clicking (the group brush).
    GroupBrush,
    /// A group: lock or unlock it.
    ToggleLock,
    /// A group: make it the current group, or stop.
    ToggleCurrent,
}

/// Context-menu commands of the design nodes (and member sets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesignCommand {
    /// Select the frames of the node.
    Select,
    /// Design preferences of steel or concrete.
    Preferences(crate::design::DesignKind),
    /// Select the frames and show their overwrites in the properties panel.
    Overwrites,
    /// The check sheet of the frame with the largest ratio.
    CheckSheet,
    /// Start the steel or concrete design.
    Start(crate::design::DesignKind),
}

/// What happened in the tree this frame (applied after drawing).
#[derive(Debug, Clone, Copy)]
pub(crate) enum Action {
    Toggle(Node),
    Click(usize, Modifiers),
    Double(Entry),
    Menu(MenuCommand, Entry),
    Design(DesignCommand, Entry),
}

/// Runs a design command on a design node or member set entry.
pub fn run_design(app: &mut KeystoneApp, nav: &mut Navigator, cmd: DesignCommand, entry: Entry, ctx: &egui::Context) {
    let frames = entry_frames(&app.state, entry);
    let s = &mut app.state;
    match cmd {
        DesignCommand::Select => {
            s.selection.clear();
            s.selection.frames = frames;
            s.status = format!("Selected {} frame(s)", s.selection.frames.len());
            if nav.follow {
                let sel = s.selection.clone();
                zoom_to(s, &sel);
            }
        }
        DesignCommand::Preferences(kind) => crate::design::windows::open_preferences(s, kind),
        DesignCommand::Overwrites => {
            s.selection.clear();
            s.selection.frames = frames;
            app.show_inspector = true;
            app.state.status = "Design overwrites: Design group of the properties panel".into();
        }
        DesignCommand::CheckSheet => {
            let best = frames
                .iter()
                .filter_map(|&f| crate::design::row_of(s, f).map(|(_, r)| (f, r.color_ratio.unwrap_or(-1.0))))
                .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)))
                .map(|x| x.0);
            if let Some(f) = best {
                s.selection.clear();
                s.selection.frames.insert(f);
                crate::design::sheet::open(s, f);
            }
        }
        DesignCommand::Start(kind) => crate::design::start(s, kind, ctx),
    }
    if let Entry::Item(item) = entry {
        nav.current = Some(item);
    }
    nav.seen = app.state.selection.clone();
}

pub(crate) fn apply(app: &mut KeystoneApp, nav: &mut Navigator, action: Action, ctx: &egui::Context) {
    match action {
        Action::Toggle(node) => {
            let open = nav.expanded.contains(&node);
            nav.set_expanded(node, !open);
        }
        Action::Click(index, modifiers) => {
            let Some(Entry::Item(item)) = nav.rows.get(index).map(|r| r.entry) else { return };
            click_item(app, nav, index, item, modifiers);
        }
        Action::Double(entry) => match entry {
            Entry::Item(Item::Joint(_) | Item::Frame(_) | Item::Area(_)) => {
                let sel = objects(&app.state.model, entry);
                zoom_to(&mut app.state, &sel);
            }
            Entry::Item(_) => run(app, nav, MenuCommand::Edit, entry),
            Entry::Node(n) => {
                let open = nav.expanded.contains(&n);
                nav.set_expanded(n, !open);
            }
        },
        Action::Menu(cmd, entry) => run(app, nav, cmd, entry),
        Action::Design(cmd, entry) => run_design(app, nav, cmd, entry, ctx),
    }
}

/// A click on an object row: selects joints, frames and areas (Ctrl/Cmd adds or
/// removes, Shift adds the range from the last click); picks the drawing
/// section, the shown load pattern or the current item for the others.
fn click_item(app: &mut KeystoneApp, nav: &mut Navigator, index: usize, item: Item, modifiers: Modifiers) {
    let s = &mut app.state;
    match item {
        Item::Joint(_) | Item::Frame(_) | Item::Area(_) => {
            let range_from = nav.anchor.filter(|_| modifiers.shift).and_then(|a| nav.row_of(a));
            if let Some(from) = range_from {
                let (lo, hi) = (from.min(index), from.max(index));
                for r in &nav.rows[lo..=hi] {
                    match r.entry {
                        Entry::Item(Item::Joint(id)) => {
                            s.selection.joints.insert(id);
                        }
                        Entry::Item(Item::Frame(id)) => {
                            s.selection.frames.insert(id);
                        }
                        Entry::Item(Item::Area(id)) => {
                            s.selection.areas.insert(id);
                        }
                        _ => {}
                    }
                }
            } else {
                if !modifiers.command && !modifiers.ctrl {
                    s.selection.clear();
                }
                let sel = &mut s.selection;
                match item {
                    Item::Joint(id) if !sel.joints.insert(id) => {
                        sel.joints.remove(&id);
                    }
                    Item::Frame(id) if !sel.frames.insert(id) => {
                        sel.frames.remove(&id);
                    }
                    Item::Area(id) if !sel.areas.insert(id) => {
                        sel.areas.remove(&id);
                    }
                    _ => {}
                }
                nav.anchor = Some(item);
            }
            if nav.follow {
                let sel = s.selection.clone();
                zoom_to(s, &sel);
            }
        }
        Item::Section(id) => {
            s.active_section = Some(id);
            s.status = format!("Drawing section: {}", s.model.sections.name_of(id));
        }
        Item::ShellSection(id) => {
            s.active_shell_section = Some(id);
            s.status = format!("Area drawing section: {}", s.model.shell_sections.name_of(id));
        }
        Item::Pattern(id) => {
            s.display.loads = if s.display.loads == Some(id) { None } else { Some(id) };
        }
        Item::Group(_) | Item::SavedSelection(_) => {
            let mode = if modifiers.command || modifiers.ctrl { keystone_session::SelectMode::Add } else { keystone_session::SelectMode::Replace };
            let (objects, what) = match item {
                Item::Group(id) => (s.model.group_objects(id), format!("group {}", s.model.groups.name_of(id))),
                Item::SavedSelection(id) => (s.session.saved_selection_objects(id), format!("saved selection {}", s.model.selection_rules.name_of(id))),
                _ => unreachable!(),
            };
            crate::dialogs::groups::select(s, &objects, mode, &what);
            if nav.follow {
                let sel = s.selection.clone();
                zoom_to(s, &sel);
            }
        }
        Item::LoadArea(id) => {
            if !modifiers.command && !modifiers.ctrl {
                s.selection.clear();
            }
            if !s.session.selection.load_areas.insert(id) {
                s.session.selection.load_areas.remove(&id);
            }
        }
        Item::Storey(_) | Item::SupportType(_) | Item::ReleaseType(_) => {
            // A storey: its floor and the columns and walls below it; a
            // support or release type: its joints or frames.
            let sel = objects(&s.model, Entry::Item(item));
            if !modifiers.command && !modifiers.ctrl {
                s.selection.clear();
            }
            s.session.selection.joints.extend(sel.joints);
            s.session.selection.frames.extend(sel.frames);
            s.session.selection.areas.extend(sel.areas);
            if nav.follow {
                let sel = s.selection.clone();
                zoom_to(s, &sel);
            }
        }
        Item::MemberSet(id) => {
            if !modifiers.command && !modifiers.ctrl {
                s.selection.clear();
            }
            if let Some(set) = s.session.model.member_sets.get(id) {
                s.session.selection.frames.extend(set.frames.iter().copied());
            }
            if nav.follow {
                let sel = s.selection.clone();
                zoom_to(s, &sel);
            }
        }
        _ => {}
    }
    nav.current = Some(item);
    // Our own change: do not scroll to it as if it came from a window.
    nav.seen = app.state.selection.clone();
}

/// Runs a context-menu command on a tree entry.
pub fn run(app: &mut KeystoneApp, nav: &mut Navigator, cmd: MenuCommand, entry: Entry) {
    let objs = objects(&app.state.model, entry);
    match cmd {
        MenuCommand::New => new_object(app, entry),
        MenuCommand::Edit => match entry {
            Entry::Item(Item::MemberSet(_)) | Entry::Node(Node::Class(Class::MemberSets)) => {
                app.table_editor.open = true;
                app.table_editor.set_table(crate::tables::schema::TableId::MemberSets);
            }
            Entry::Item(item @ Item::Group(id)) => {
                app.dialogs.groups.open_at(Some(id));
                nav.current = Some(item);
            }
            Entry::Item(item @ Item::Constraint(_)) => {
                app.dialogs.constraints.open_define(&app.state);
                nav.current = Some(item);
            }
            Entry::Item(item @ Item::SavedSelection(id)) => {
                app.dialogs.rules.load(&app.state, id);
                nav.current = Some(item);
            }
            Entry::Item(item @ Item::LoadArea(id)) => {
                app.state.selection.clear();
                app.state.session.selection.load_areas.insert(id);
                app.dialogs.floor_loads.open();
                nav.current = Some(item);
            }
            // A free load: its pattern shown and the free load window open on it.
            Entry::Item(item @ Item::FreeLoad(k)) => {
                if let Some(p) = app.state.model.free_loads.get(k).map(|l| l.pattern) {
                    app.state.display.loads = Some(p);
                }
                app.dialogs.loads.open_free(&app.state);
                nav.current = Some(item);
            }
            Entry::Item(item @ Item::JointPattern(_)) => {
                app.dialogs.joint_patterns.open();
                nav.current = Some(item);
            }
            Entry::Item(item @ (Item::Seismic | Item::Wind | Item::Storey(_) | Item::SectionCut(_) | Item::ResultLine(_))) => {
                match item {
                    Item::Seismic => app.dialogs.seismic.open(),
                    Item::Wind => app.dialogs.wind.open(),
                    Item::Storey(_) => app.dialogs.storeys.open(),
                    Item::SectionCut(id) => app.dialogs.section_cuts.open_at(&app.state, Some(id)),
                    Item::ResultLine(id) => app.dialogs.result_lines.open_at(&app.state, Some(id)),
                    _ => {}
                }
                nav.current = Some(item);
            }
            Entry::Item(item) if item.define_item().is_some() => {
                app.dialogs.edit_item(&app.state, item.define_item().expect("define item"));
                nav.current = Some(item);
            }
            _ if entry.class().is_some_and(Class::is_geometry) => {
                app.state.selection = objs;
                app.show_inspector = true;
                app.state.status = "Edit the selected objects in the inspector".into();
            }
            Entry::Node(Node::Class(_)) => new_object(app, entry),
            _ => {}
        },
        MenuCommand::Delete => delete(&mut app.state, entry),
        MenuCommand::SelectKind => {
            let sel = kind_objects(&app.state.model, entry);
            let n = count(&sel);
            app.state.selection = sel;
            app.state.status = format!("Selected {n} object(s)");
            if nav.follow {
                let sel = app.state.selection.clone();
                zoom_to(&mut app.state, &sel);
            }
        }
        MenuCommand::ShowOnly => show_only(&mut app.state, &objs),
        MenuCommand::Hide => hide(&mut app.state, &objs),
        MenuCommand::ShowAll => show_all(&mut app.state),
        MenuCommand::ZoomTo => zoom_to(&mut app.state, &objs),
        MenuCommand::Table => {
            app.table_editor.open = true;
            app.table_editor.set_table(crate::tables::schema::TableId::Groups);
        }
        MenuCommand::ColourByGroup => {
            app.state.display.color_mode = ColorMode::Group;
            app.state.status = "Colouring the model by group (navigator, Display tab: the groups shown)".into();
        }
        MenuCommand::GroupBrush => {
            if let Entry::Item(Item::Group(id)) = entry {
                app.set_tool(Tool::Select);
                app.state.set_group_brush(Some(id));
            }
        }
        MenuCommand::ToggleLock => {
            if let Entry::Item(Item::Group(id)) = entry {
                let locked = app.state.model.groups.get(id).is_some_and(|g| g.locked);
                let r = app.state.session.set_group_locked(id, !locked);
                app.state.apply(r);
            }
        }
        MenuCommand::ToggleCurrent => {
            if let Entry::Item(Item::Group(id)) = entry {
                let next = (app.state.session.current_group() != Some(id)).then_some(id);
                crate::dialogs::groups::set_current(&mut app.state, next);
            }
        }
    }
    nav.seen = app.state.selection.clone();
}

/// "New…": drawing tools for joints, frames and areas (with the group's
/// section), the define window for everything else.
fn new_object(app: &mut KeystoneApp, entry: Entry) {
    let d = &mut app.dialogs;
    match entry {
        _ if entry.class() == Some(Class::MemberSets) => {
            let frames = app.state.selection.frames.clone();
            let mut probe = app.state.model.clone();
            match keystone_core::groups::member_set::create_member_set(&mut probe, &frames, None) {
                Ok(id) => {
                    let name = probe.member_sets[id].name.clone();
                    app.state.edit(&format!("Created member set {name} from {} frame(s)", frames.len()), |m| {
                        let _ = keystone_core::groups::member_set::create_member_set(m, &frames, Some(&name));
                    });
                }
                Err(e) => app.state.status = format!("New member set: select the frames of one continuous member first ({e})"),
            }
        }
        Entry::Node(Node::FramesOf(s)) => {
            app.state.active_section = Some(s);
            app.set_tool(Tool::DrawFrame);
        }
        Entry::Node(Node::AreasOf(s)) => {
            app.state.active_shell_section = Some(s);
            app.set_tool(Tool::DrawArea);
        }
        _ => match entry.class() {
            Some(Class::Joints) => app.set_tool(Tool::DrawJoint),
            Some(Class::Frames) => app.set_tool(Tool::DrawFrame),
            Some(Class::Areas) => app.set_tool(Tool::DrawArea),
            Some(Class::Openings) => {
                app.state.opening_rect = false;
                app.set_tool(Tool::DrawOpening);
            }
            Some(Class::Materials) => d.materials.open = true,
            Some(Class::Sections) => d.sections.open = true,
            Some(Class::ShellSections) => d.shell_sections.open = true,
            Some(Class::SupportTypes) => app.dialogs.supports.open(&app.state),
            Some(Class::ReleaseTypes) => app.dialogs.releases.open(&app.state),
            Some(Class::Diaphragms) => d.diaphragms.open(),
            Some(Class::Constraints) => d.constraints.open_define(&app.state),
            Some(Class::Patterns) => d.patterns.open(),
            Some(Class::Cases) => d.cases.open = true,
            Some(Class::Combos) => d.combos.open = true,
            Some(Class::Spectra) => d.spectra.open = true,
            Some(Class::TimeFunctions) => d.time_functions.open(),
            Some(Class::SteelDesign) => crate::design::windows::open_preferences(&mut app.state, crate::design::DesignKind::Steel),
            Some(Class::ConcreteDesign) => crate::design::windows::open_preferences(&mut app.state, crate::design::DesignKind::Concrete),
            Some(Class::Groups) => app.dialogs.groups.open_at(None),
            Some(Class::SavedSelections) => app.dialogs.rules.open_new(&app.state),
            Some(Class::LoadAreas) => app.set_tool(Tool::DrawLoadArea),
            Some(Class::FreeLoads) => app.dialogs.loads.open_free(&app.state),
            Some(Class::JointPatterns) => d.joint_patterns.open(),
            Some(Class::SeismicLoads) => app.dialogs.seismic.open(),
            Some(Class::WindLoads) => app.dialogs.wind.open(),
            Some(Class::Storeys) => app.dialogs.storeys.open(),
            Some(Class::SectionCuts) => app.dialogs.section_cuts.open_at(&app.state, None),
            Some(Class::ResultLines) => app.dialogs.result_lines.open_at(&app.state, None),
            Some(Class::Supports) => app.state.status = "Select joints, then Assign › Joint › Restraints (or the support buttons)".into(),
            Some(Class::Releases) => app.state.status = "Select frames, then Assign › Frame › Releases".into(),
            Some(Class::Loads) => match entry {
                // Shows that pattern's loads in the model windows.
                Entry::Node(Node::LoadsOf(p)) => app.state.display.loads = Some(p),
                _ => app.state.status = "Select objects, then Assign › Joint / Frame / Area loads…".into(),
            },
            Some(Class::MemberSets | Class::DesignOverwrites | Class::DesignUnsupported) | None => {}
        },
    }
}
