//! Define › Grid systems… (RFEM 6 "Building grids", SAP2000 "Define Grid
//! System Data"): the global grid and further named grid systems (rotated,
//! offset or cylindrical). Per direction a table Label | Spacing | Ordinate
//! (edit either: a spacing moves the line and every line after it, an
//! ordinate moves only its line), insert/delete rows, a pattern line
//! ("0, 4*6, 7.5"), visibility and bubble end per line, a live plan or
//! elevation preview with dimensions, origin and rotation, and "glue joints
//! to grid lines" (moved lines carry their joints, one undo step).

use super::*;
use keystone_core::{BubbleEnd, GridDef, GridKind, PatternMode, StoreyRange, auto_label};

/// One grid line being edited.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub label: String,
    /// The label follows the line's place (A, B, C… renumbered when lines
    /// are inserted or deleted); typing a label makes it the line's own.
    pub auto: bool,
    /// m, or degrees for the angles of a cylindrical grid.
    pub ordinate: f64,
    pub visible: bool,
    pub bubble: BubbleEnd,
    /// Ordinate when the window was opened (for "glue joints to grid lines").
    orig: Option<f64>,
}

impl Row {
    fn new(ordinate: f64) -> Self {
        Self { label: String::new(), auto: true, ordinate, visible: true, bubble: BubbleEnd::Start, orig: None }
    }
}

/// A grid system being edited.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub name: String,
    pub kind: GridKind,
    /// m (global coordinates).
    pub origin: [f64; 3],
    /// Degrees about Z.
    pub rotation: f64,
    /// Inclination: degrees about the turned Y', then the turned X''
    /// (Cartesian systems only).
    pub tilt: [f64; 2],
    pub visible: bool,
    pub dimensions: bool,
    /// The storeys the system applies to (all when `None`).
    pub storeys: Option<StoreyRange>,
    pub rows: [Vec<Row>; 3],
    /// The system as loaded (joints glued to its lines move in its axes);
    /// `None` for a system added in this window.
    loaded: Option<GridDef>,
}

impl Draft {
    fn from_def(def: &GridDef, own: impl Fn(usize, usize) -> bool) -> Self {
        let rows = [0, 1, 2].map(|axis| {
            def.lines[axis]
                .iter()
                .enumerate()
                .map(|(k, l)| Row { label: l.label.clone(), auto: !own(axis, k), ordinate: l.ordinate, visible: l.visible, bubble: l.bubble, orig: Some(l.ordinate) })
                .collect()
        });
        Self {
            name: def.name.clone(),
            kind: def.kind,
            origin: def.origin,
            rotation: def.rotation,
            tilt: def.tilt,
            visible: def.visible,
            dimensions: def.dimensions,
            storeys: def.storeys.clone(),
            rows,
            loaded: Some(def.clone()),
        }
    }

    fn new_system(name: String, kind: GridKind) -> Self {
        let (a, b): (Vec<f64>, Vec<f64>) = match kind {
            GridKind::Cartesian => (vec![0.0, 6.0, 12.0], vec![0.0, 6.0]),
            GridKind::Cylindrical => (vec![5.0, 10.0], (0..12).map(|k| k as f64 * 30.0).collect()),
        };
        let mut d = Self {
            name,
            kind,
            origin: [0.0; 3],
            rotation: 0.0,
            tilt: [0.0; 2],
            visible: true,
            dimensions: false,
            storeys: None,
            rows: [a.into_iter().map(Row::new).collect(), b.into_iter().map(Row::new).collect(), Vec::new()],
            loaded: None,
        };
        for axis in 0..3 {
            d.relabel(axis);
        }
        d
    }

    /// True for the angle direction of a cylindrical grid (degrees).
    pub fn is_angle(&self, axis: usize) -> bool {
        self.kind.is_angle(axis)
    }

    /// Automatic labels on the rows that follow their place.
    fn relabel(&mut self, axis: usize) {
        for (k, r) in self.rows[axis].iter_mut().enumerate() {
            if r.auto {
                r.label = auto_label(axis, k);
            }
        }
    }

    /// The grid system (lines sorted by ordinate, automatic labels by place).
    pub fn to_def(&self) -> GridDef {
        let lines = [0, 1, 2].map(|axis| {
            let mut rows = self.rows[axis].clone();
            rows.sort_by(|a, b| a.ordinate.total_cmp(&b.ordinate));
            rows.iter()
                .enumerate()
                .map(|(k, r)| keystone_core::GridLine {
                    ordinate: r.ordinate,
                    label: if r.auto || r.label.trim().is_empty() { auto_label(axis, k) } else { r.label.trim().to_string() },
                    visible: r.visible,
                    bubble: r.bubble,
                })
                .collect()
        });
        GridDef {
            name: self.name.trim().to_string(),
            kind: self.kind,
            origin: self.origin,
            rotation: self.rotation,
            lines,
            visible: self.visible,
            dimensions: self.dimensions,
            storeys: self.storeys.clone(),
            tilt: if self.kind == GridKind::Cartesian { self.tilt } else { [0.0; 2] },
        }
    }

    /// Spacing to the previous row (`None` for the first).
    pub fn spacing(&self, axis: usize, k: usize) -> Option<f64> {
        (k > 0).then(|| self.rows[axis][k].ordinate - self.rows[axis][k - 1].ordinate)
    }

    /// Sets the spacing before row `k`: the row and every row after it move.
    pub fn set_spacing(&mut self, axis: usize, k: usize, spacing: f64) {
        let Some(old) = self.spacing(axis, k) else { return };
        let d = spacing - old;
        for r in self.rows[axis].iter_mut().skip(k) {
            r.ordinate += d;
        }
    }

    /// Moves row `k` only (the spacings on both sides change).
    pub fn set_ordinate(&mut self, axis: usize, k: usize, ordinate: f64) {
        if let Some(r) = self.rows[axis].get_mut(k) {
            r.ordinate = ordinate;
        }
    }

    /// A typical spacing for new lines of a direction.
    fn default_step(&self, axis: usize) -> f64 {
        if self.is_angle(axis) {
            30.0
        } else if axis == 2 {
            3.0
        } else {
            6.0
        }
    }

    /// Inserts a line before row `k`: halfway to the previous line, or one
    /// spacing before the first.
    pub fn insert(&mut self, axis: usize, k: usize) {
        let rows = &self.rows[axis];
        let at = match (k.checked_sub(1).and_then(|p| rows.get(p)), rows.get(k)) {
            (Some(a), Some(b)) => (a.ordinate + b.ordinate) / 2.0,
            (None, Some(b)) => b.ordinate - rows.get(1).map_or(self.default_step(axis), |c| c.ordinate - b.ordinate),
            (Some(a), None) => a.ordinate + self.default_step(axis),
            (None, None) => 0.0,
        };
        self.rows[axis].insert(k.min(self.rows[axis].len()), Row::new(at));
        self.relabel(axis);
    }

    /// Adds a line after the last one, one spacing further.
    pub fn add(&mut self, axis: usize) {
        let rows = &self.rows[axis];
        let at = match rows.len() {
            0 => 0.0,
            1 => rows[0].ordinate + self.default_step(axis),
            n => rows[n - 1].ordinate + (rows[n - 1].ordinate - rows[n - 2].ordinate).max(1e-3),
        };
        self.rows[axis].push(Row::new(at));
        self.relabel(axis);
    }

    pub fn delete(&mut self, axis: usize, k: usize) {
        if k < self.rows[axis].len() {
            self.rows[axis].remove(k);
            self.relabel(axis);
        }
    }

    /// Labels every line of a direction with letters or numbers.
    pub fn label_all(&mut self, axis: usize, letters: bool) {
        for (k, r) in self.rows[axis].iter_mut().enumerate() {
            let label = if letters { keystone_core::letter_label(k) } else { (k + 1).to_string() };
            r.auto = label == auto_label(axis, k);
            r.label = label;
        }
    }

    fn shown(&self, axis: usize, units: &UnitSystem, v: f64) -> f64 {
        if self.is_angle(axis) { v } else { units.to_display(Quantity::Length, v) }
    }

    fn stored(&self, axis: usize, units: &UnitSystem, v: f64) -> f64 {
        if self.is_angle(axis) { v } else { units.from_display(Quantity::Length, v) }
    }

    /// The lines of a direction as a pattern ("0, 3*6, 7.5"), display units.
    pub fn pattern(&self, axis: usize, mode: PatternMode, units: &UnitSystem) -> String {
        let mut v: Vec<f64> = self.rows[axis].iter().map(|r| r.ordinate).collect();
        v.sort_by(f64::total_cmp);
        keystone_core::format_pattern(&v, mode, |x| fmt_num(self.shown(axis, units, x)))
    }

    /// Replaces the lines of a direction by a pattern (display units). With
    /// as many lines as before, line k stays line k (its label, and for the
    /// glue its original place); otherwise lines keep their own labels where
    /// a new line falls on an old one.
    pub fn set_pattern(&mut self, axis: usize, text: &str, mode: PatternMode, units: &UnitSystem) -> Result<(), String> {
        let values = keystone_core::parse_pattern(text, mode)?;
        let new: Vec<f64> = values.iter().map(|&v| self.stored(axis, units, v)).collect();
        if self.is_angle(axis) {
            if let (Some(a), Some(b)) = (new.first(), new.last()) {
                if b - a >= 360.0 - 1e-9 {
                    return Err(format!("The angles span {}°: at most 360° minus one spacing (0, 11*30 for a full circle)", fmt_num(b - a)));
                }
            }
        }
        if self.kind == GridKind::Cylindrical && axis == 0 && new.iter().any(|r| *r < 0.0) {
            return Err("Radii must not be negative".into());
        }
        let old = std::mem::take(&mut self.rows[axis]);
        let rows: Vec<Row> = if old.len() == new.len() {
            old.into_iter().zip(&new).map(|(r, &o)| Row { ordinate: o, ..r }).collect()
        } else {
            new.iter()
                .map(|&o| match old.iter().find(|r| (r.ordinate - o).abs() < 1e-9) {
                    Some(r) => Row { ordinate: o, ..r.clone() },
                    None => Row::new(o),
                })
                .collect()
        };
        self.rows[axis] = rows;
        self.relabel(axis);
        Ok(())
    }

    /// (old, new) ordinates of the lines that moved since the window opened.
    pub fn moves(&self) -> keystone_core::LineMoves {
        [0, 1, 2].map(|axis| self.rows[axis].iter().filter_map(|r| r.orig.filter(|o| (o - r.ordinate).abs() > 1e-9).map(|o| (o, r.ordinate))).collect())
    }

    fn sorted(&self, axis: usize) -> bool {
        self.rows[axis].windows(2).all(|w| w[0].ordinate <= w[1].ordinate)
    }
}

pub struct GridDialog {
    pub open: bool,
    loaded: bool,
    /// The grid systems being edited: the global grid first.
    pub drafts: Vec<Draft>,
    /// The system shown.
    pub selected: usize,
    /// The direction shown: 0 X (radius), 1 Y (angle), 2 Z.
    pub axis: usize,
    /// How the pattern line reads plain numbers (SAP2000 "display grid as").
    pub mode: PatternMode,
    /// Moving a grid line moves the joints on it (SAP2000 "glue to grid lines").
    pub glue: bool,
    /// Pattern text per direction while it is being typed.
    pattern: [Option<String>; 3],
    pattern_error: Option<String>,
    error: Option<String>,
    note: Option<String>,
    /// The row under the pointer, highlighted in the preview.
    hover: Option<usize>,
    /// A close waiting for an answer about unapplied edits.
    unsaved: widgets::Unsaved<()>,
    /// The system whose origin is being picked at a joint.
    origin_for: Option<usize>,
}

impl Default for GridDialog {
    fn default() -> Self {
        Self {
            open: false,
            loaded: false,
            drafts: Vec::new(),
            selected: 0,
            axis: 0,
            mode: PatternMode::Spacing,
            glue: false,
            pattern: Default::default(),
            pattern_error: None,
            error: None,
            note: None,
            hover: None,
            unsaved: widgets::Unsaved::default(),
            origin_for: None,
        }
    }
}

impl GridDialog {
    pub fn open(&mut self) {
        self.open = true;
        self.loaded = false;
    }

    /// Reads the model's grid systems into the drafts.
    pub fn load(&mut self, state: &State) {
        let g = &state.model.grid;
        self.drafts = vec![Draft::from_def(&g.global(), |axis, k| g.has_own_label(axis, k))];
        self.drafts.extend(g.systems.iter().map(|d| Draft::from_def(d, |axis, k| d.lines[axis][k].label != auto_label(axis, k))));
        self.selected = self.selected.min(self.drafts.len() - 1);
        self.pattern = Default::default();
        self.pattern_error = None;
        self.error = None;
        self.loaded = true;
    }

    /// The drafts differ from the model's grid systems (or a pattern is
    /// being typed).
    pub fn dirty(&self, state: &State) -> bool {
        if !self.loaded {
            return false;
        }
        let g = &state.model.grid;
        let model = std::iter::once(g.global()).chain(g.systems.iter().cloned());
        self.pattern.iter().any(Option::is_some) || self.drafts.iter().map(Draft::to_def).ne(model)
    }

    /// The last error (Apply refused) or note shown in the window.
    pub fn message(&self) -> Option<&str> {
        self.error.as_deref().or(self.note.as_deref())
    }

    /// The draft of the system shown.
    pub fn draft(&mut self) -> &mut Draft {
        &mut self.drafts[self.selected]
    }

    /// Writes the drafts to the model (one undo step; joints on moved lines
    /// follow them with "glue"). Returns the number of joints moved.
    pub fn apply(&mut self, state: &mut State) -> Result<usize, String> {
        let defs: Vec<GridDef> = self.drafts.iter().map(Draft::to_def).collect();
        for d in &defs {
            d.validate()?;
        }
        let mut names: Vec<String> = defs.iter().map(|d| d.name.to_lowercase()).collect();
        names.sort();
        if let Some(w) = names.windows(2).find(|w| w[0] == w[1]) {
            return Err(format!("Two grid systems are named {}", w[0]));
        }
        // Grid systems are also load coordinate systems: renames follow in
        // the loads, systems loads use stay (see `coord_systems.rs`).
        let renames = super::coord_systems::grid_renames(&self.drafts.iter().skip(1).map(|d| (d.loaded.as_ref().map(|l| l.name.clone()), d.name.trim().to_string())).collect::<Vec<_>>(), &state.model)?;
        let glue: Vec<(GridDef, keystone_core::LineMoves)> = if self.glue {
            self.drafts.iter().filter_map(|d| Some((d.loaded.clone()?, d.moves()))).filter(|(_, m)| m.iter().any(|v| !v.is_empty())).collect()
        } else {
            Vec::new()
        };
        let old = state.model.grid.clone();
        let mut moved = 0;
        let f = |m: &mut Model| {
            super::coord_systems::apply_renames(m, &renames);
            m.grid.set_all(&defs);
            for (def, mv) in &glue {
                moved += keystone_core::glue_joints(m, def, mv);
            }
        };
        // Labels, visibility, bubbles, dimensions and further systems leave
        // the analysis valid; moving global lines changes "auto" area meshes.
        let same_lines = glue.is_empty() && {
            let mut g = old.clone();
            g.set_all(&defs);
            (&g.x, &g.y, &g.z) == (&old.x, &old.y, &old.z)
        };
        let changed = if same_lines { state.session.edit_keeping_results("Edited the grid systems", f) } else { state.session.edit("Edited the grid systems", f) };
        if let Some(c) = changed {
            state.after_change(c);
        }
        // A view along a line that is gone shows 3D; the coordinate system too.
        if state.view != crate::state::ViewPlane::ThreeD && state.view.plane(&state.model.grid).is_none() {
            state.view = crate::state::ViewPlane::ThreeD;
        }
        if state.aids.csys >= state.model.grid.csys_names().len() {
            state.aids.csys = 0;
        }
        state.fit_requested = true;
        self.load(state);
        self.note = Some(if moved > 0 { format!("Applied: {moved} joints moved with their grid lines") } else { "Applied".into() });
        Ok(moved)
    }

    pub(crate) fn show(&mut self, ctx: &Context, state: &mut State) {
        if !self.open {
            return;
        }
        if !self.loaded {
            self.load(state);
        }
        // A joint picked as the origin of a system (Pick at a joint…).
        if let Some(p) = state.aids.picked_origin.take() {
            if let Some(d) = self.origin_for.take().and_then(|k| self.drafts.get_mut(k)) {
                d.origin = p;
            }
        }
        let u = state.units();
        let storeys: Vec<String> = state.model.storeys_bottom_up().into_iter().map(|(_, s)| s.name.clone()).collect();
        let mut open = true;
        let mut action: Option<bool> = None; // Some(close)
        let mut cancel = false;
        crate::util::dialog(ctx, "Grid systems").open(&mut open).default_width(900.0).resizable(false).show(ctx, |ui| {
            match self.unsaved.prompt(ui, "Grid systems") {
                Some((widgets::Answer::Apply, _)) => action = Some(true),
                Some((widgets::Answer::Discard, _)) => cancel = true,
                _ => {}
            }
            widgets::window_body(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(560.0);
                        self.systems_ui(ui, &u, &storeys, state);
                        ui.separator();
                        self.lines_ui(ui, &u);
                    });
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        let d = &self.drafts[self.selected];
                        preview(ui, d, self.axis, &u, self.hover);
                        ui.label(RichText::new(preview_note(d)).small().weak());
                    });
                });
                ui.separator();
                ui.checkbox(&mut self.glue, "Glue joints to grid lines")
                    .on_hover_text("Moving a grid line moves the joints on it (and the frames and areas on them), in one undo step. Joints on a line keep their other coordinates.");
                if let Some(e) = &self.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                } else if let Some(n) = &self.note {
                    ui.label(RichText::new(n).weak());
                }
            });
            match widgets::edit_footer(ui, self.dirty(state), None) {
                Some(widgets::Footer::Ok) => action = Some(true),
                Some(widgets::Footer::Apply) => action = Some(false),
                Some(widgets::Footer::Cancel) => cancel = true,
                None => {}
            }
        });
        // The title-bar close asks first when there are unapplied edits.
        if !open && !cancel && action.is_none() && self.unsaved.request(widgets::Pending::Close, self.dirty(state)).is_none() {
            open = true;
        }
        if let Some(close) = action {
            self.commit_pattern(&u);
            match self.apply(state) {
                Ok(_) => {
                    self.error = None;
                    if close {
                        open = false;
                    }
                }
                Err(e) => self.error = Some(e),
            }
        }
        if cancel {
            open = false;
        }
        if !open {
            self.loaded = false;
            self.unsaved.clear();
        }
        self.open = open;
    }

    /// The pattern being typed, applied to its direction (when valid).
    fn commit_pattern(&mut self, u: &UnitSystem) {
        let axis = self.axis;
        if let Some(text) = self.pattern[axis].take() {
            let mode = self.mode;
            match self.drafts[self.selected].set_pattern(axis, &text, mode, u) {
                Ok(()) => self.pattern_error = None,
                Err(e) => {
                    self.pattern_error = Some(e);
                    self.pattern[axis] = Some(text);
                }
            }
        }
    }

    /// The list of grid systems and the properties of the one shown.
    fn systems_ui(&mut self, ui: &mut Ui, u: &UnitSystem, storeys: &[String], state: &mut State) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Grid system").strong());
            let names: Vec<String> = self.drafts.iter().map(|d| d.name.clone()).collect();
            let mut sel = self.selected;
            egui::ComboBox::from_id_salt("grid_system").selected_text(&names[sel]).width(140.0).show_ui(ui, |ui| {
                for (i, n) in names.iter().enumerate() {
                    ui.selectable_value(&mut sel, i, n);
                }
            });
            if sel != self.selected {
                self.select(sel, u);
            }
            let fresh = |drafts: &Vec<Draft>| (2..).map(|n| format!("Grid {n}")).find(|c| !drafts.iter().any(|d| &d.name == c)).unwrap();
            if ui.button("Add Cartesian").on_hover_text("A further grid system: X, Y and Z lines with their own origin and rotation (a wing at an angle, an offset block)").clicked() {
                let name = fresh(&self.drafts);
                self.drafts.push(Draft::new_system(name, GridKind::Cartesian));
                self.select(self.drafts.len() - 1, u);
            }
            if ui.button("Add cylindrical").on_hover_text("Circles (radii), radial lines (angles in degrees) and Z lines about the origin (round buildings, curved façades)").clicked() {
                let name = fresh(&self.drafts);
                self.drafts.push(Draft::new_system(name, GridKind::Cylindrical));
                self.select(self.drafts.len() - 1, u);
            }
            let r = ui.add_enabled(self.selected > 0, egui::Button::new("Delete"));
            if self.selected == 0 {
                r.on_disabled_hover_text("The global grid stays (its lines can all be deleted)");
            } else if r.on_hover_text("Delete this grid system (joints and members stay)").clicked() {
                self.drafts.remove(self.selected);
                self.select(self.selected - 1, u);
            }
        });
        let global = self.selected == 0;
        let d = &mut self.drafts[self.selected];
        egui::Grid::new("grid_system_props").num_columns(4).spacing([10.0, 4.0]).show(ui, |ui| {
            ui.label("Name");
            ui.add_enabled(!global, egui::TextEdit::singleline(&mut d.name).desired_width(140.0));
            ui.label("Type");
            ui.label(d.kind.label());
            ui.end_row();
            ui.label("Origin");
            ui.add_enabled_ui(!global, |ui| {
                ui.horizontal(|ui| {
                    for (k, n) in ["X0", "Y0", "Z0"].iter().enumerate() {
                        ui.label(*n);
                        widgets::quantity(ui, &mut d.origin[k], Quantity::Length, u);
                    }
                });
            })
            .response
            .on_disabled_hover_text("The global grid is at the model origin. Add a grid system for an offset or rotated grid.");
            if ui
                .add_enabled(!global, egui::Button::new("At a joint…"))
                .on_hover_text("Pick a joint in a model window: the system's origin moves there (Esc cancels)")
                .on_disabled_hover_text("The global grid is at the model origin")
                .clicked()
            {
                self.origin_for = Some(self.selected);
                state.aids.picking = Some(crate::drawing::Picking::GridOrigin(Vec::new()));
                state.status = "Grid origin: pick a joint".into();
            }
            ui.label("Rotation");
            ui.add_enabled_ui(!global, |ui| widgets::formula_value(ui, &mut d.rotation, "°", 1.0))
                .response
                .on_hover_text("About Z, counter-clockwise from global X")
                .on_disabled_hover_text("The global grid is not rotated");
            ui.end_row();
            // Inclined grid (Cartesian): then about its turned Y' and X''.
            let cartesian = d.kind == GridKind::Cartesian;
            ui.label("Inclination");
            ui.add_enabled_ui(!global && cartesian, |ui| {
                ui.horizontal(|ui| {
                    ui.label("about Y'");
                    widgets::formula_value(ui, &mut d.tilt[0], "°", 1.0);
                    ui.label("then about X''");
                    widgets::formula_value(ui, &mut d.tilt[1], "°", 1.0);
                });
            })
            .response
            .on_hover_text("An inclined grid: after the rotation about Z the system turns about its own Y', then about its own X'' (right-hand rule). Its levels are planes normal to its Z; plans and elevations along its lines are inclined views.")
            .on_disabled_hover_text(if global { "The global grid is not rotated" } else { "A cylindrical grid turns about Z only" });
            ui.label("");
            ui.label("");
            ui.end_row();
            ui.label("Show");
            ui.horizontal(|ui| {
                ui.checkbox(&mut d.visible, "Lines").on_hover_text("Show the grid in the model windows; hidden grids are not snapped to");
                ui.checkbox(&mut d.dimensions, "Dimensions").on_hover_text("Dimension strings between the grid lines in plans and elevations");
            });
            ui.end_row();
            ui.label("Storeys");
            storey_range_ui(ui, &mut d.storeys, storeys);
            ui.end_row();
        });
    }

    fn select(&mut self, k: usize, u: &UnitSystem) {
        self.commit_pattern(u);
        self.pattern = Default::default();
        self.pattern_error = None;
        self.selected = k;
    }

    /// The tabs per direction, the pattern line and the table of lines.
    fn lines_ui(&mut self, ui: &mut Ui, u: &UnitSystem) {
        let kind = self.drafts[self.selected].kind;
        let names = match kind {
            GridKind::Cartesian => ["X lines", "Y lines", "Z lines (levels)"],
            GridKind::Cylindrical => ["R: radii (circles)", "T: angles (radial lines)", "Z lines (levels)"],
        };
        ui.horizontal(|ui| {
            for (k, n) in names.iter().enumerate() {
                let count = self.drafts[self.selected].rows[k].len();
                if ui.selectable_label(self.axis == k, format!("{n} ({count})")).clicked() && self.axis != k {
                    self.commit_pattern(u);
                    self.axis = k;
                }
            }
        });
        let axis = self.axis;
        let angle = self.drafts[self.selected].is_angle(axis);
        let unit = if angle { "°".to_string() } else { u.length.label().to_string() };
        // Pattern line.
        ui.horizontal(|ui| {
            ui.label("Pattern");
            let shown = self.pattern[axis].clone().unwrap_or_else(|| self.drafts[self.selected].pattern(axis, self.mode, u));
            let mut text = shown.clone();
            let tip = match self.mode {
                PatternMode::Spacing => format!(
                    "The first value is the first line, every further number the spacing to the next line ({unit}).\nn*s adds n lines s apart (RFEM: \"4*5000\" = four more lines at 5000).\n\nExample: 0, 4*6, 7.5 → lines at 0, 6, 12, 18, 24, 31.5.\nSpaces or commas separate the values; Enter applies."
                ),
                PatternMode::Ordinates => format!(
                    "Every number is the position of a line ({unit}); positions must increase.\nn*s adds n lines s apart after the previous one.\n\nExample: 0, 4*6, 31.5 → lines at 0, 6, 12, 18, 24, 31.5.\nSpaces or commas separate the values; Enter applies."
                ),
            };
            let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(300.0).hint_text("0, 4*6, 7.5")).on_hover_text(tip);
            if r.changed() {
                self.pattern[axis] = Some(text);
            }
            let enter = r.lost_focus();
            if (enter || ui.button("Generate").on_hover_text("Replace the lines of this direction by the pattern").clicked()) && self.pattern[axis].is_some() {
                self.commit_pattern(u);
            }
            ui.label(&unit);
        });
        if let Some(e) = &self.pattern_error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
        ui.horizontal(|ui| {
            ui.label("Display as").on_hover_text("How the pattern line reads plain numbers (SAP2000 \"Display grids as\")");
            let before = self.mode;
            ui.radio_value(&mut self.mode, PatternMode::Spacing, "Spacing").on_hover_text("First line, then spacings: 0, 4*6, 7.5");
            ui.radio_value(&mut self.mode, PatternMode::Ordinates, "Ordinates").on_hover_text("Positions: 0, 4*6, 31.5 (RFEM's coordinate list)");
            if self.mode != before {
                // Re-read the typed pattern in the new mode only if it was applied.
                self.pattern[axis] = None;
                self.pattern_error = None;
            }
        });
        // Table.
        let d = &mut self.drafts[self.selected];
        let mut insert: Option<usize> = None;
        let mut delete: Option<usize> = None;
        let mut hover = None;
        let suffix = if angle { "°" } else { "" };
        egui::ScrollArea::vertical().max_height(260.0).id_salt(("grid_rows", self.selected, axis)).show(ui, |ui| {
            egui::Grid::new(("grid_table", self.selected, axis)).striped(true).num_columns(8).spacing([8.0, 3.0]).show(ui, |ui| {
                ui.label(RichText::new("#").weak());
                ui.strong("Label");
                ui.strong(format!("Spacing ({unit})"));
                ui.strong(format!("Ordinate ({unit})"));
                ui.strong("Visible");
                ui.strong("Bubble");
                ui.label("");
                ui.label("");
                ui.end_row();
                for k in 0..d.rows[axis].len() {
                    let row_start = ui.cursor().min;
                    ui.label(RichText::new((k + 1).to_string()).weak());
                    let mut label = d.rows[axis][k].label.clone();
                    let r = ui.add(egui::TextEdit::singleline(&mut label).desired_width(56.0)).on_hover_text("Typed labels stay with their line; empty for an automatic label");
                    if r.changed() {
                        let row = &mut d.rows[axis][k];
                        row.auto = label.trim().is_empty();
                        row.label = label;
                        if row.auto {
                            d.relabel(axis);
                        }
                    }
                    match d.spacing(axis, k) {
                        Some(s) => {
                            let mut v = d.shown(axis, u, s);
                            let r = widgets::formula_value(ui, &mut v, suffix, 0.01).on_hover_text("Spacing to the previous line: this line and the lines after it move");
                            if r.changed() {
                                let si = d.stored(axis, u, v);
                                d.set_spacing(axis, k, si);
                            }
                        }
                        None => {
                            ui.label(RichText::new("—").weak());
                        }
                    }
                    let mut v = d.shown(axis, u, d.rows[axis][k].ordinate);
                    let r = widgets::formula_value(ui, &mut v, suffix, 0.01).on_hover_text("Position from the system's origin: only this line moves");
                    if r.changed() {
                        let si = d.stored(axis, u, v);
                        d.set_ordinate(axis, k, si);
                    }
                    ui.checkbox(&mut d.rows[axis][k].visible, "");
                    let bubble = &mut d.rows[axis][k].bubble;
                    egui::ComboBox::from_id_salt(("bubble", axis, k)).selected_text(bubble.label()).width(60.0).show_ui(ui, |ui| {
                        for b in BubbleEnd::ALL {
                            ui.selectable_value(bubble, b, b.label());
                        }
                    });
                    if ui.small_button("Insert").on_hover_text("Insert a line before this one (halfway to the previous line)").clicked() {
                        insert = Some(k);
                    }
                    if ui.small_button("Delete").on_hover_text("Delete this line (the other lines stay where they are)").clicked() {
                        delete = Some(k);
                    }
                    let row_rect = egui::Rect::from_min_max(row_start, egui::pos2(ui.max_rect().right(), ui.cursor().min.y + 20.0));
                    if ui.rect_contains_pointer(row_rect) {
                        hover = Some(k);
                    }
                    ui.end_row();
                }
            });
        });
        self.hover = hover;
        if let Some(k) = insert {
            d.insert(axis, k);
        }
        if let Some(k) = delete {
            d.delete(axis, k);
        }
        if !d.sorted(axis) {
            ui.colored_label(ui.visuals().warn_fg_color, "The lines are not in order: they are sorted (labels stay with their lines) on Apply.");
        }
        ui.horizontal(|ui| {
            if ui.button("Add line").on_hover_text("A line after the last one, one spacing further").clicked() {
                d.add(axis);
            }
            ui.label(RichText::new("Labels").weak());
            if ui.small_button("A, B, C…").clicked() {
                d.label_all(axis, true);
            }
            if ui.small_button("1, 2, 3…").clicked() {
                d.label_all(axis, false);
            }
            if axis == 2 && self.selected == 0 {
                ui.label(RichText::new("Storeys keep their own levels: Define › Storeys (floors)…").small().weak());
            }
        });
        if axis == 2 && d.rows[2].is_empty() && self.selected > 0 {
            ui.label(RichText::new("No Z lines: the grid is drawn and snapped to on every plan.").small().weak());
        }
    }
}

/// The storey range of a grid system: all storeys, or from one storey up to
/// another (ETABS: a grid system's story range).
fn storey_range_ui(ui: &mut Ui, range: &mut Option<StoreyRange>, storeys: &[String]) {
    ui.horizontal(|ui| {
        if storeys.is_empty() {
            ui.label(RichText::new("All (the model has no storeys)").weak());
            return;
        }
        let mut limited = range.is_some();
        if ui.radio(!limited, "All").on_hover_text("The grid shows on every floor and over the full height").clicked() {
            limited = false;
        }
        if ui.radio(limited, "From").on_hover_text("The grid shows only in plans of these storeys' floors and between their levels in elevations").clicked() {
            limited = true;
        }
        if !limited {
            *range = None;
            return;
        }
        let r = range.get_or_insert_with(|| StoreyRange { bottom: storeys[0].clone(), top: storeys[storeys.len() - 1].clone() });
        for (k, name) in [(0, "bottom"), (1, "top")] {
            if k == 1 {
                ui.label("to");
            }
            let value = if k == 0 { &mut r.bottom } else { &mut r.top };
            let missing = !storeys.contains(value);
            let text = if missing { format!("{value} (deleted)") } else { value.clone() };
            egui::ComboBox::from_id_salt(("grid_storeys", name)).selected_text(text).width(110.0).show_ui(ui, |ui| {
                for s in storeys {
                    if ui.selectable_label(value == s, s).clicked() {
                        *value = s.clone();
                    }
                }
            });
        }
        // Keep bottom ≤ top.
        let (b, t) = (storeys.iter().position(|s| *s == r.bottom), storeys.iter().position(|s| *s == r.top));
        if let (Some(b), Some(t)) = (b, t) {
            if b > t {
                std::mem::swap(&mut r.bottom, &mut r.top);
            }
        }
    });
}

/// What the preview shows, in words.
fn preview_note(d: &Draft) -> String {
    let mut s = match d.kind {
        GridKind::Cartesian => "Plan in the system's own axes".to_string(),
        GridKind::Cylindrical => "Plan in the system's own axes (angles counter-clockwise from its X)".to_string(),
    };
    if d.rotation.abs() > 1e-9 {
        s.push_str(&format!("; turned {}° in the model", fmt_num(d.rotation)));
    }
    if d.kind == GridKind::Cartesian && d.tilt != [0.0, 0.0] {
        s.push_str(&format!("; inclined {}° about Y', {}° about X''", fmt_num(d.tilt[0]), fmt_num(d.tilt[1])));
    }
    s
}

/// A live plan of the system shown (X and Y tabs) with bubbles and
/// spacings, or its Z levels as an elevation (Z tab).
fn preview(ui: &mut Ui, d: &Draft, axis: usize, units: &UnitSystem, hover: Option<usize>) {
    let size = egui::vec2(310.0, 310.0);
    if axis == 2 {
        let mut def = d.to_def();
        def.origin = [0.0; 3];
        let levels: Vec<f64> = def.lines[2].iter().map(|l| l.ordinate + d.origin[2]).collect();
        let names: Vec<String> = def.lines[2].iter().map(|l| l.label.clone()).collect();
        if levels.len() >= 2 {
            super::floor_stack::stack_preview(ui, &levels, &names, 0, units);
        } else {
            ui.allocate_exact_size(size, egui::Sense::hover());
        }
        return;
    }
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter_at(rect);
    let v = ui.visuals();
    p.rect_filled(rect, 2.0, v.extreme_bg_color);
    let mut def = d.to_def();
    def.origin = [0.0; 3];
    def.rotation = 0.0;
    def.tilt = [0.0; 2];
    // Extent of the lines first, then the scale, then the extension (in pixels).
    let probe = def.plan_lines(0.0, 0.0);
    let pts: Vec<[f64; 3]> = probe.iter().flat_map(|l| l.shape.polyline(48)).collect();
    if pts.is_empty() {
        p.text(rect.center(), egui::Align2::CENTER_CENTER, "No lines", egui::FontId::proportional(12.0), v.weak_text_color());
        return;
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in &pts {
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    let margin = 52.0f32;
    let inner = rect.shrink(margin);
    let span = [(hi[0] - lo[0]).max(1e-6), (hi[1] - lo[1]).max(1e-6)];
    let scale = (inner.width() as f64 / span[0]).min(inner.height() as f64 / span[1]);
    let scale = if scale.is_finite() { scale } else { 1.0 };
    let center = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let to = |q: [f64; 3]| egui::pos2(inner.center().x + ((q[0] - center[0]) * scale) as f32, inner.center().y - ((q[1] - center[1]) * scale) as f32);
    let ext = 22.0 / scale;
    let line = egui::Stroke::new(1.0, v.text_color().gamma_multiply(0.7));
    let accent = egui::Stroke::new(2.0, v.selection.stroke.color);
    let font = egui::FontId::proportional(10.0);
    for l in def.plan_lines(0.0, ext) {
        // The hovered row of the shown direction (rows are in table order, lines sorted).
        let hovered = hover.is_some_and(|k| l.axis == axis && d.rows[axis].get(k).is_some_and(|r| (r.ordinate - def.lines[axis][l.index].ordinate).abs() < 1e-12));
        let pts: Vec<egui::Pos2> = l.shape.polyline(96).into_iter().map(to).collect();
        let stroke = if hovered { accent } else { line };
        if def.lines[l.axis][l.index].visible {
            p.add(egui::Shape::line(pts.clone(), stroke));
        } else {
            for s in egui::Shape::dashed_line(&pts, stroke, 3.0, 4.0) {
                p.add(s);
            }
        }
        let n = pts.len();
        let r = (8.0f32).max(3.5 + 3.0 * l.label.chars().count() as f32);
        let bubble = |at: egui::Pos2, next: egui::Pos2| {
            let c = at + (at - next).normalized() * (2.0 + r);
            p.circle(c, r, v.extreme_bg_color, egui::Stroke::new(1.0, v.text_color()));
            p.text(c, egui::Align2::CENTER_CENTER, &l.label, font.clone(), v.text_color());
        };
        if l.shape.is_full_circle() {
            if l.bubble != BubbleEnd::None {
                let c = pts[n / 8];
                p.circle(c, r, v.extreme_bg_color, egui::Stroke::new(1.0, v.text_color()));
                p.text(c, egui::Align2::CENTER_CENTER, &l.label, font.clone(), v.text_color());
            }
            continue;
        }
        if l.bubble.at_start() {
            bubble(pts[0], pts[1.min(n - 1)]);
        }
        if l.bubble.at_end() {
            bubble(pts[n - 1], pts[n.saturating_sub(2)]);
        }
    }
    // Spacings: Cartesian X along the bottom, Y along the left; radii along the first radial line.
    let weak = v.weak_text_color();
    let dim = egui::Stroke::new(1.0, weak);
    let fmt = |a: usize, s: f64| if d.is_angle(a) { format!("{}°", fmt_num(s)) } else { fmt_num(units.to_display(Quantity::Length, s)) };
    let chain = |ticks: Vec<egui::Pos2>, texts: Vec<String>, vertical: bool| {
        let (Some(&a), Some(&b)) = (ticks.first(), ticks.last()) else { return };
        p.line_segment([a, b], dim);
        for t in &ticks {
            p.line_segment([*t + egui::vec2(-3.0, 3.0), *t + egui::vec2(3.0, -3.0)], dim);
        }
        for (w, text) in ticks.windows(2).zip(texts) {
            let mid = w[0] + (w[1] - w[0]) / 2.0;
            if vertical {
                p.text(mid + egui::vec2(-4.0, 0.0), egui::Align2::RIGHT_CENTER, text, font.clone(), weak);
            } else {
                p.text(mid + egui::vec2(0.0, 3.0), egui::Align2::CENTER_TOP, text, font.clone(), weak);
            }
        }
    };
    let ords = |a: usize| def.lines[a].iter().filter(|l| l.visible).map(|l| l.ordinate).collect::<Vec<f64>>();
    let texts = |a: usize, o: &[f64]| o.windows(2).map(|w| fmt(a, w[1] - w[0])).collect::<Vec<String>>();
    match d.kind {
        GridKind::Cartesian => {
            let (xs, ys) = (ords(0), ords(1));
            let y0 = ys.first().copied().unwrap_or(0.0);
            let x0 = xs.first().copied().unwrap_or(0.0);
            if xs.len() >= 2 {
                chain(xs.iter().map(|&x| to([x, y0, 0.0]) + egui::vec2(0.0, 11.0)).collect(), texts(0, &xs), false);
            }
            if ys.len() >= 2 {
                chain(ys.iter().map(|&y| to([x0, y, 0.0]) + egui::vec2(-11.0, 0.0)).collect(), texts(1, &ys), true);
            }
        }
        GridKind::Cylindrical => {
            let radii: Vec<f64> = std::iter::once(0.0).chain(ords(0).into_iter().filter(|r| *r > 1e-12)).collect();
            let t0 = ords(1).first().copied().unwrap_or(0.0).to_radians();
            if radii.len() >= 2 {
                let ticks = radii.iter().map(|&r| to([r * t0.cos(), r * t0.sin(), 0.0]) + egui::vec2(0.0, 9.0)).collect();
                chain(ticks, texts(0, &radii), false);
            }
        }
    }
}
