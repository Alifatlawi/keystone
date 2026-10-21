//! Drawing of the table editor: tab bar, tool bar and the virtualised table.

use super::*;

impl TableEditor {
    /// Draws the docked panel (when open). Call before the central panel.
    pub fn show(&mut self, ui: &mut Ui, state: &mut State) {
        // The table sets and import windows (also opened from the File menu).
        self.exchange.show(&ui.ctx().clone(), state);
        if !self.open {
            return;
        }
        let ctx = ui.ctx().clone();
        self.sync(&ctx, state);
        let panel = if self.collapsed {
            egui::Panel::bottom("table_editor_bar")
                .resizable(false)
                .exact_size(30.0)
        } else {
            egui::Panel::bottom("table_editor")
                .resizable(true)
                .default_size(270.0)
                .size_range(150.0..=1200.0)
        };
        let r = panel.show(ui, |ui| self.contents(ui, state));
        self.rect = r.response.rect;
        let press = ctx.input(|i| {
            if i.pointer.any_pressed() {
                i.pointer.interact_pos()
            } else {
                None
            }
        });
        if let Some(p) = press {
            self.active = self.rect.contains(p);
        }
    }

    fn contents(&mut self, ui: &mut Ui, state: &mut State) {
        self.tab_bar(ui, state);
        if self.collapsed {
            return;
        }
        self.tool_bar(ui, state);
        if self.table.is_result() && state.results.is_none() {
            ui.add_space(12.0);
            ui.vertical_centered(|ui| {
                ui.weak("No analysis results: run the analysis to fill the result tables.")
            });
            return;
        }
        self.table_ui(ui, state);
    }

    fn tab_bar(&mut self, ui: &mut Ui, state: &State) {
        let available = results::available_in(state);
        ui.horizontal(|ui| {
            // Right end first (close, collapse, last message); the tabs scroll in the rest.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let close = ui
                    .small_button("×")
                    .on_hover_text("Close the table editor (View > Table editor)");
                close.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Close table editor"));
                if close.clicked() {
                    self.open = false;
                }
                let (label, tip) = if self.collapsed {
                    ("Expand", "Show the table rows")
                } else {
                    ("Collapse", "Show only the tabs")
                };
                if ui.small_button(label).on_hover_text(tip).clicked() {
                    self.collapsed = !self.collapsed;
                }
                if let Some(m) = &self.message {
                    let color = if m.error {
                        ui.visuals().warn_fg_color
                    } else {
                        ui.visuals().weak_text_color()
                    };
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    let width = ui
                        .painter()
                        .layout_no_wrap(m.text.clone(), font, color)
                        .size()
                        .x;
                    let width = width.min(ui.available_width() * 0.4) + 4.0;
                    let r = ui.add_sized(
                        [width, 18.0],
                        egui::Label::new(RichText::new(&m.text).color(color)).truncate(),
                    );
                    if !m.detail.is_empty() {
                        r.on_hover_text(&m.detail);
                    }
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    egui::ScrollArea::horizontal()
                        .id_salt("table_editor_tabs")
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| self.tabs(ui, &available, &state.model));
                        });
                });
            });
        });
    }

    fn tabs(&mut self, ui: &mut Ui, available: &[ResultTable], model: &keystone_core::Model) {
        ui.spacing_mut().item_spacing.x = 2.0;
        let current = self.table.category();
        for cat in Category::ALL {
            if cat == Category::Results && available.is_empty() && current != Category::Results {
                continue;
            }
            let selected = cat == current;
            let r = ui.selectable_label(selected, RichText::new(cat.title()).strong());
            r.widget_info(|| {
                WidgetInfo::selected(
                    Role::Button,
                    true,
                    selected,
                    format!("{} tables", cat.title()),
                )
            });
            if r.clicked() {
                let t = self.remembered.get(&cat).copied().filter(|t| {
                    !t.is_result() || available.iter().any(|a| TableId::Result(*a) == *t)
                });
                let t = t
                    .or_else(|| cat.tables().first().copied())
                    .or_else(|| available.first().map(|a| TableId::Result(*a)));
                if let Some(t) = t {
                    self.set_table(t);
                }
            }
        }
        ui.separator();
        let tabs: Vec<TableId> = match self.table.category() {
            Category::Results => {
                let mut v: Vec<TableId> = available.iter().map(|a| TableId::Result(*a)).collect();
                if !v.contains(&self.table) {
                    v.insert(0, self.table);
                }
                v
            }
            c => c.tables().iter().copied().filter(|t| t.is_shown(model) || *t == self.table).collect(),
        };
        for t in tabs {
            let selected = t == self.table;
            let r = ui.selectable_label(selected, t.title());
            r.widget_info(|| {
                WidgetInfo::selected(Role::Button, true, selected, format!("{} table", t.title()))
            });
            if r.clicked() {
                self.set_table(t);
            }
        }
    }

    fn tool_bar(&mut self, ui: &mut Ui, state: &mut State) {
        let t = self.table;
        let mut add = false;
        let mut delete = false;
        let mut copy = false;
        let mut export = None;
        let mut open_sets = false;
        let mut import = false;
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Filter rows").desired_width(150.0))
                .on_hover_text("Show only rows containing this text in any column");
            if ui
                .checkbox(&mut self.selection_only, "Selection only")
                .on_hover_text("Show only rows of the joints, frames and areas selected in the model windows")
                .changed()
            {
                self.view_dirty = true;
            }
            let m = &state.session.model;
            if !m.groups.is_empty() || !m.selection_rules.is_empty() || self.object_filter.is_some() {
                let current = self.object_filter.and_then(|f| f.label(m)).unwrap_or_else(|| "All objects".into());
                let mut chosen = None;
                egui::ComboBox::from_id_salt("table_object_filter")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(self.object_filter.is_none(), "All objects").clicked() {
                            chosen = Some(None);
                        }
                        let options = m.groups.ids().map(ObjectFilter::Group).chain(m.selection_rules.ids().map(ObjectFilter::Saved));
                        for f in options {
                            if ui.selectable_label(self.object_filter == Some(f), f.label(m).unwrap_or_default()).clicked() {
                                chosen = Some(Some(f));
                            }
                        }
                    })
                    .response
                    .on_hover_text("Show only rows about the objects of a group or a saved rule-based selection");
                if let Some(f) = chosen {
                    self.object_filter = f;
                }
            }
            if let TableId::Result(r) = t {
                if r.per_source() {
                    let shown = crate::layout::commands::first_source(state).map(|s| state.model.source_name(s).to_string()).unwrap_or_default();
                    ui.checkbox(&mut self.all_cases, "All output cases").on_hover_text(format!(
                        "List every load case and combination instead of the one shown in the model windows ({shown})"
                    ));
                }
            }
            ui.separator();
            let has_rows = self.cache.as_ref().is_some_and(|c| !c.rows.is_empty());
            let any_selected = self.any_selected(state);
            if t.can_add() {
                let tip = match t {
                    TableId::Frames => "Add a frame between the two selected joints",
                    TableId::Areas => "Add an area on the 3 or 4 selected joints",
                    TableId::Openings => "Add an opening on the selected corner joints (3 or more, in one plane)",
                    TableId::JointLoads => "Add a load row for each selected joint",
                    TableId::FrameLoads => "Add a load row for each selected frame",
                    TableId::AreaLoads => "Add a load row for each selected area",
                    _ => "Add a row with default values",
                };
                add = ui.button("Add row").on_hover_text(tip).clicked();
            }
            if t.can_delete() {
                delete = ui
                    .add_enabled(any_selected, egui::Button::new("Delete rows"))
                    .on_hover_text("Delete the selected rows; joints take their frames, areas and loads along")
                    .on_disabled_hover_text("Select rows to delete")
                    .clicked();
            }
            let k = shortcut_key();
            copy = ui
                .add_enabled(has_rows, egui::Button::new("Copy rows"))
                .on_hover_text(format!("Copy the selected rows (all shown rows if none is selected) as tab-separated text with a header ({k}+C)"))
                .clicked();
            ui.menu_button("Export", |ui| {
                if ui.add_enabled(has_rows, egui::Button::new("This table to Excel…")).on_hover_text("The rows shown (filtered and sorted), units in the headers, objects with their ID").clicked() {
                    export = Some("xlsx");
                    ui.close();
                }
                if ui.add_enabled(has_rows, egui::Button::new("This table to CSV…")).clicked() {
                    export = Some("csv");
                    ui.close();
                }
                ui.separator();
                if ui.button("Table sets…").on_hover_text("Choose tables and a filter, save them as a set, export them to Excel or CSV").clicked() {
                    open_sets = true;
                    ui.close();
                }
            })
            .response
            .on_hover_text("Export this table or a table set to Excel or CSV");
            if ui
                .button("Import…")
                .on_hover_text("Read an edited Excel workbook or CSV file into the model: every change is listed first, then applied as one undoable step")
                .clicked()
            {
                import = true;
            }
            if !t.is_result() {
                ui.weak(format!("{k}+V pastes")).on_hover_text(
                    "Paste tab-separated rows (e.g. from a spreadsheet) while the table is active. A header line maps columns by name \
                     (units in the header are converted); without one, columns are taken in table order. Rows with an ID update \
                     that object (also when renamed); rows whose name exists update that object; other names add rows; empty \
                     cells keep their value. The paste is one undoable step.",
                );
            }
            ui.separator();
            let total = self.total_rows();
            let shown = self.view.len();
            ui.label(if shown == total { format!("{total} rows") } else { format!("{shown} of {total} rows") });
        });
        if add {
            self.add_row(state);
        }
        if delete {
            self.delete_selected(state);
        }
        if copy {
            self.copy(ui.ctx(), state);
        }
        if open_sets {
            self.exchange.open_sets(state);
        }
        if import {
            self.exchange.pick_and_import(state, Some(self.table));
        }
        if let Some(kind) = export {
            self.export_shown(state, kind);
        }
    }

    /// Asks for a file and exports the table shown (as shown).
    fn export_shown(&mut self, state: &mut State, kind: &str) {
        let stem = state.path.as_ref().and_then(|p| p.file_stem()).and_then(|s| s.to_str()).unwrap_or("model").to_string();
        let name = format!("{stem}_{}", self.table.key().replace('-', "_"));
        let path = if kind == "xlsx" {
            rfd::FileDialog::new().add_filter("Excel workbook", &["xlsx"]).set_file_name(format!("{name}.xlsx")).save_file()
        } else {
            rfd::FileDialog::new().set_title("Choose a folder for the CSV table").pick_folder()
        };
        let Some(path) = path else { return };
        match exchange_ui::export_shown(self, state, &path) {
            Ok(s) => {
                state.status = s.clone();
                self.set_message(s, "", false);
            }
            Err(e) => self.set_message(format!("Not exported: {e}"), "", true),
        }
    }

    fn table_ui(&mut self, ui: &mut Ui, state: &mut State) {
        let Some(c) = &self.cache else { return };
        let t = self.table;
        let mut actions: Vec<Action> = Vec::new();
        let syncs = self.syncs_objects(c);
        let edit_id = ui.make_persistent_id("table_editor_cell");
        let weak = ui.visuals().weak_text_color();
        let error_stroke = egui::Stroke::new(1.5, ui.visuals().error_fg_color);
        let ncols = c.headers.len();
        if ncols == 0 {
            return;
        }
        // Wide tables scroll sideways instead of widening the panel.
        egui::ScrollArea::horizontal()
            .id_salt(("table_editor_columns", t))
            .show(ui, |ui| {
                let mut tb = TableBuilder::new(ui)
                    .id_salt(("table_editor", t))
                    .striped(true)
                    .resizable(true)
                    .sense(Sense::click())
                    .auto_shrink(false)
                    .min_scrolled_height(0.0)
                    .cell_layout(Layout::left_to_right(Align::Center));
                for (k, h) in c.headers.iter().enumerate() {
                    let base: f32 = match (c.kinds[k], h.as_str()) {
                        (ColKind::Bool, _) => 36.0,
                        (ColKind::Text, "Joints" | "Items") | (ColKind::Fixed, "Details") => 200.0,
                        (ColKind::Name | ColKind::Text, _) => 64.0,
                        (ColKind::Num | ColKind::LoadValue, _) => 74.0,
                        (ColKind::Choice, _) => 112.0,
                        (ColKind::Fixed, _) => 80.0,
                    };
                    let w = base.max(h.chars().count() as f32 * 7.0 + 18.0).min(260.0);
                    tb = tb.column(if k + 1 == ncols {
                        Column::remainder().at_least(w)
                    } else {
                        Column::initial(w).at_least(28.0).clip(true)
                    });
                }
                if let Some(r) = self.scroll_to.take() {
                    tb = tb.scroll_to_row(r, Some(Align::Center));
                }
                let sort = self.sort;
                let editing = &mut self.editing;
                let view = &self.view;
                let local_sel = &self.local_sel;
                let last_click = &mut self.last_click;
                let sel = &state.selection;
                let model = &state.model;
                // On-screen names follow the project's naming; copies keep the headers as built.
                let (naming, terms) = (crate::terms::naming(model), crate::terms::table_terms(t));
                tb.header(HEADER_HEIGHT, |mut header| {
                    for (k, h) in c.headers.iter().enumerate() {
                        header.col(|ui| {
                            let mut text = RichText::new(crate::terms::header(naming, terms, h)).strong();
                            if c.kinds[k] == ColKind::Fixed && !t.is_result() {
                                text = text.color(weak);
                            }
                            let r = ui.add(egui::Button::new(text).frame(false)).on_hover_text(
                                "Sort by this column (again: reverse, third time: unsorted)",
                            );
                            if let Some((_, asc)) = sort.filter(|s| s.0 == k) {
                                let x = r.rect.right() + 6.0;
                                let y = r.rect.center().y;
                                let pts = if asc {
                                    vec![
                                        egui::pos2(x - 4.0, y + 2.0),
                                        egui::pos2(x + 4.0, y + 2.0),
                                        egui::pos2(x, y - 3.0),
                                    ]
                                } else {
                                    vec![
                                        egui::pos2(x - 4.0, y - 2.0),
                                        egui::pos2(x + 4.0, y - 2.0),
                                        egui::pos2(x, y + 3.0),
                                    ]
                                };
                                ui.painter().add(egui::Shape::convex_polygon(
                                    pts,
                                    ui.visuals().text_color(),
                                    egui::Stroke::NONE,
                                ));
                            }
                            if r.clicked() {
                                actions.push(Action::Sort(k));
                            }
                        });
                    }
                })
                .body(|body| {
                    body.rows(ROW_HEIGHT, view.len(), |mut row| {
                        let pos = row.index();
                        let r = &c.rows[view[pos]];
                        let selected = if syncs {
                            r.obj.is_some_and(|o| o.is_selected(sel))
                        } else {
                            local_sel.contains(&r.key)
                        };
                        row.set_selected(selected);
                        // Loads a generator owns are read-only (shown faint).
                        let owner = if t.is_load() { row_owner(model, r.key) } else { None };
                        for (k, cell) in r.cells.iter().enumerate() {
                            let kind = c.kinds[k];
                            let is_editing = editing
                                .as_ref()
                                .is_some_and(|e| e.key == r.key && e.col == k);
                            let (_, resp) = row.col(|ui| {
                                if is_editing {
                                    let ed = editing.as_mut().unwrap();
                                    let te = ui.add(
                                        egui::TextEdit::singleline(&mut ed.text)
                                            .id(edit_id)
                                            .desired_width(f32::INFINITY)
                                            .margin(egui::vec2(2.0, 0.0)),
                                    );
                                    if ed.focus {
                                        te.request_focus();
                                        ed.focus = false;
                                    } else if ed.select_all && te.has_focus() {
                                        // Typing replaces the old value.
                                        if let Some(mut st) =
                                            egui::TextEdit::load_state(ui.ctx(), edit_id)
                                        {
                                            let n = ed.text.chars().count();
                                            st.cursor.set_char_range(Some(
                                                egui::text::CCursorRange::two(
                                                    egui::text::CCursor::new(0),
                                                    egui::text::CCursor::new(n),
                                                ),
                                            ));
                                            egui::TextEdit::store_state(ui.ctx(), edit_id, st);
                                        }
                                        ed.select_all = false;
                                    }
                                    if let Some(err) = &ed.error {
                                        ui.painter().rect_stroke(
                                            te.rect.expand(1.0),
                                            2.0,
                                            error_stroke,
                                            egui::StrokeKind::Outside,
                                        );
                                        te.show_tooltip_text(
                                            RichText::new(err).color(ui.visuals().error_fg_color),
                                        );
                                    }
                                    if te.lost_focus() {
                                        let how = ui.input(|i| {
                                            if i.key_pressed(Key::Escape) {
                                                Finish::Escape
                                            } else if i.key_pressed(Key::Enter) {
                                                Finish::Enter
                                            } else if i.key_pressed(Key::Tab) {
                                                Finish::Tab
                                            } else {
                                                Finish::Lost
                                            }
                                        });
                                        actions.push(Action::Finish(how));
                                    }
                                } else if kind == ColKind::Bool {
                                    let mut on = cell == "Yes";
                                    let cb = ui.checkbox(&mut on, "");
                                    let title = columns(t).get(k).map_or("", |c| c.title);
                                    cb.widget_info(|| {
                                        WidgetInfo::selected(
                                            Role::CheckBox,
                                            true,
                                            on,
                                            format!("{title} of {}", r.cells[0]),
                                        )
                                    });
                                    if cb.changed() {
                                        actions.push(Action::Set(r.key, k, parse::fmt_bool(on)));
                                    }
                                } else {
                                    let mut text = RichText::new(cell);
                                    if (kind == ColKind::Fixed && !t.is_result()) || owner.is_some() {
                                        text = text.color(weak);
                                    }
                                    let label = egui::Label::new(text).selectable(false).truncate();
                                    if c.numeric[k] {
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| ui.add(label),
                                        );
                                    } else {
                                        ui.add(label);
                                    }
                                }
                            });
                            if is_editing {
                                continue;
                            }
                            if resp.clicked() {
                                let (mods, now) = resp.ctx.input(|i| (i.modifiers, i.time));
                                actions.push(Action::Click(pos, mods));
                                // A second click on the same cell edits it (counted here
                                // as well, since an extra pass can make it a "triple").
                                let again = last_click.is_some_and(|(key, col, at)| {
                                    key == r.key && col == k && now - at < DOUBLE_CLICK
                                });
                                let double =
                                    again || resp.double_clicked() || resp.triple_clicked();
                                *last_click = (!double).then_some((r.key, k, now));
                                if double
                                    && !matches!(kind, ColKind::Fixed | ColKind::Bool)
                                    && !t.is_result()
                                    && owner.is_none()
                                {
                                    actions.push(Action::Edit(r.key, k));
                                }
                            }
                            if resp.secondary_clicked() && !selected {
                                actions.push(Action::Click(pos, Modifiers::NONE));
                            }
                            resp.context_menu(|ui| {
                                let editable = !t.is_result()
                                    && !matches!(kind, ColKind::Fixed | ColKind::Bool)
                                    && owner.is_none();
                                if editable && ui.button("Edit cell").clicked() {
                                    actions.push(Action::Edit(r.key, k));
                                }
                                if let Some(o) = owner {
                                    ui.label(RichText::new(format!("Generated by {}: read-only", o.label(model))).weak());
                                    if ui
                                        .button(format!("Disconnect the loads of {}", o.label(model)))
                                        .on_hover_text("Turn every load this generator made into ordinary loads you can edit (one undo step); a floor load area is deleted, its loads stay")
                                        .clicked()
                                    {
                                        actions.push(Action::Disconnect(o));
                                    }
                                }
                                if kind == ColKind::Choice && !t.is_result() && owner.is_none() {
                                    let options = choices(model, t, k);
                                    let title = columns(t)[k].title;
                                    ui.menu_button(format!("Set {title}"), |ui| {
                                        egui::ScrollArea::vertical().max_height(300.0).show(
                                            ui,
                                            |ui| {
                                                for o in options {
                                                    if ui.selectable_label(o == *cell, &o).clicked()
                                                    {
                                                        actions.push(Action::Set(r.key, k, o));
                                                    }
                                                }
                                            },
                                        );
                                    });
                                }
                                ui.separator();
                                if ui.button("Copy rows").clicked() {
                                    actions.push(Action::Copy);
                                }
                                if t.can_delete() && ui.button("Delete rows").clicked() {
                                    actions.push(Action::Delete);
                                }
                            });
                        }
                    });
                });
            });
        for a in actions {
            match a {
                Action::Click(pos, mods) => self.click(state, pos, mods),
                Action::Edit(key, col) => self.start_edit(key, col),
                Action::Set(key, col, text) => self.set_cell_now(state, key, col, &text),
                Action::Finish(how) => self.finish_edit(state, how),
                Action::Sort(k) => {
                    self.sort = match self.sort {
                        Some((c, true)) if c == k => Some((k, false)),
                        Some((c, false)) if c == k => None,
                        _ => Some((k, true)),
                    };
                    self.view_dirty = true;
                }
                Action::Copy => self.copy(&ui.ctx().clone(), state),
                Action::Delete => self.delete_selected(state),
                Action::Disconnect(o) => state.disconnect_generated(&[o]),
            }
        }
        if self.view_dirty {
            self.compute_view(&state.selection);
        }
    }
}
