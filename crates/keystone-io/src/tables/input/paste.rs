//! Pasting tab-separated rows (from a spreadsheet or another table) into an
//! input table. Rows are matched to existing objects by their stable ID when
//! the rows carry an "ID" column (so a renamed row updates its object instead
//! of adding a new one), else by name (loads: by pattern and loaded object, in
//! order); unknown names add new rows. The whole paste becomes one list of
//! operations that the editor applies as a single undoable edit.

use super::parse::{check_name, parse_tsv, split_header};
use super::*;
use keystone_core::*;
use std::collections::{HashMap, HashSet};

/// Title of the column with the stable object identifiers
/// ([`RowKey::stable_id`]) in copied, exported and imported tables.
pub const ID_HEADER: &str = "ID";

/// One change to the model.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Put(RowKey, Obj),
    Add(Obj),
}

/// What a paste did, for the message shown to the user.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PasteReport {
    pub updated: usize,
    pub added: usize,
    pub unchanged: usize,
    /// Updated rows whose object was renamed (matched by its ID).
    pub renamed: usize,
    /// One reason per skipped row ("row 4: X: 'abc' is not a number").
    pub skipped: Vec<String>,
    /// Pasted columns that were not used.
    pub ignored_columns: Vec<String>,
    /// Rows applied in another way than their ID asked for ("row 5: there is
    /// no ID 12 in Joints: matched by name").
    pub notes: Vec<String>,
}

impl PasteReport {
    pub fn summary(&self, table: &str) -> String {
        let mut s = format!(
            "Pasted into {table}: {} updated, {} added",
            self.updated, self.added
        );
        if self.renamed > 0 {
            s.push_str(&format!(" ({} renamed)", self.renamed));
        }
        if self.unchanged > 0 {
            s.push_str(&format!(", {} unchanged", self.unchanged));
        }
        s.push_str(&format!(", {} skipped", self.skipped.len()));
        if let Some(first) = self.skipped.first() {
            s.push_str(&format!(
                " ({first}{})",
                if self.skipped.len() > 1 { "; …" } else { "" }
            ));
        }
        s
    }

    /// Every reason, one per line.
    pub fn details(&self) -> String {
        let mut lines: Vec<String> = self.skipped.iter().take(30).cloned().collect();
        if self.skipped.len() > 30 {
            lines.push(format!(
                "… and {} more skipped rows",
                self.skipped.len() - 30
            ));
        }
        lines.extend(self.notes.iter().take(10).cloned());
        if self.notes.len() > 10 {
            lines.push(format!("… and {} more notes", self.notes.len() - 10));
        }
        if !self.ignored_columns.is_empty() {
            lines.push(format!(
                "Columns not used: {}",
                self.ignored_columns.join(", ")
            ));
        }
        lines.join("\n")
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PastePlan {
    pub ops: Vec<Op>,
    pub report: PasteReport,
}

/// Where pasted column k goes: (table column, unit from the header).
type Mapping = Vec<Option<(usize, Option<String>)>>;

/// Maps the header line to the table's columns; also returns the position
/// of the ID column. `None` when the line is not a header.
fn map_columns(
    first: &[String],
    cols: &[Col],
    units: &UnitSystem,
    report: &mut PasteReport,
) -> Option<(Mapping, Option<usize>)> {
    let titles: Vec<String> = cols.iter().map(|c| c.title.to_ascii_lowercase()).collect();
    let mut mapping = Vec::with_capacity(first.len());
    let mut matched = 0;
    let mut nonempty = 0;
    let mut unknown = Vec::new();
    let mut id = None;
    for (k, h) in first.iter().enumerate() {
        if h.trim().is_empty() {
            mapping.push(None);
            continue;
        }
        nonempty += 1;
        if id.is_none() && h.trim().eq_ignore_ascii_case(ID_HEADER) {
            matched += 1;
            id = Some(k);
            mapping.push(None);
            continue;
        }
        let (title, unit) = split_header(h);
        // Headers copied from the screen in EN names ("Iy", "uX") map too.
        let title = [TermKind::Section, TermKind::GlobalDof].into_iter().find_map(|k| sap_name(k, title.trim())).unwrap_or(title);
        match titles.iter().position(|t| *t == title.to_ascii_lowercase()) {
            Some(k) => {
                matched += 1;
                let current = cols[k].q.map(|q| q.label(units));
                let unit = unit
                    .filter(|u| current.as_deref() != Some(*u) && cols[k].q.is_some())
                    .map(String::from);
                mapping.push(Some((k, unit)));
            }
            None => {
                unknown.push(h.trim().to_string());
                mapping.push(None);
            }
        }
    }
    if matched == 0 || matched * 2 < nonempty {
        return None;
    }
    report.ignored_columns = unknown;
    Some((mapping, id))
}

/// Identifies the object a pasted load row is about.
fn load_target(ctx: &Ctx, t: TableId, name: &str) -> Result<u32, String> {
    let n = name.trim();
    match t {
        TableId::JointLoads => ctx
            .joint(n)
            .map(|j| j.0)
            .ok_or_else(|| format!("there is no joint '{n}'")),
        TableId::FrameLoads => ctx
            .frame(n)
            .map(|f| f.0)
            .ok_or_else(|| format!("there is no frame '{n}'")),
        _ => ctx
            .area(n)
            .map(|a| a.0)
            .ok_or_else(|| format!("there is no area '{n}'")),
    }
}

/// Existing loads by (pattern, object), in list order.
fn load_index(m: &Model, t: TableId) -> HashMap<(PatternId, u32), Vec<RowKey>> {
    let mut map: HashMap<(PatternId, u32), Vec<RowKey>> = HashMap::new();
    match t {
        // Loads a floor load area generated are not matched (read-only).
        TableId::JointLoads => m.joint_loads.iter().enumerate().filter(|(_, l)| l.generated.is_none()).for_each(|(k, l)| {
            map.entry((l.pattern, l.joint.0))
                .or_default()
                .push(RowKey::JointLoad(k))
        }),
        TableId::FrameLoads => m.frame_loads.iter().enumerate().filter(|(_, l)| l.generated.is_none()).for_each(|(k, l)| {
            map.entry((l.pattern, l.frame.0))
                .or_default()
                .push(RowKey::FrameLoad(k))
        }),
        _ => m.area_loads.iter().enumerate().for_each(|(k, l)| {
            map.entry((l.pattern, l.area.0))
                .or_default()
                .push(RowKey::AreaLoad(k))
        }),
    }
    map
}

fn new_load(t: TableId, pattern: PatternId, target: u32) -> Obj {
    match t {
        TableId::JointLoads => Obj::JointLoad(JointLoad {
            pattern,
            joint: JointId(target),
            values: [0.0; 6],
            generated: None,
            local: false,
            system: None,
        }),
        TableId::FrameLoads => Obj::FrameLoad(FrameLoad {
            pattern,
            frame: FrameId(target),
            kind: FrameLoadKind::uniform(LoadDirection::Gravity, 0.0),
            generated: None,
            absolute: false,
            projected: false,
            joint_pattern: None,
            list: None,
            system: None,
        }),
        _ => Obj::AreaLoad(AreaLoad {
            pattern,
            area: AreaId(target),
            kind: AreaLoadKind::Uniform {
                direction: LoadDirection::Gravity,
                value: 0.0,
            },
            projected: false,
            joint_pattern: None,
            system: None,
        }),
    }
}

/// Plans pasting `text` into table `t`. Fails only when nothing can be pasted
/// (read-only table, no rows, no key column); bad rows are skipped and reported.
pub fn plan_paste(ctx: &Ctx, t: TableId, text: &str) -> Result<PastePlan, String> {
    plan_rows(ctx, t, &parse_tsv(text))
}

/// [`plan_paste`] of rows already split into cells (a spreadsheet sheet or a
/// CSV file); the first row is the header line when it names the columns,
/// else the cells are in table column order.
pub fn plan_rows(ctx: &Ctx, t: TableId, rows: &[Vec<String>]) -> Result<PastePlan, String> {
    plan_rows_since(ctx, t, rows, ctx.model)
}

/// [`plan_rows`] into `ctx`'s model, a copy of `base` already changed by
/// other tables of the same import: cells that read as `base` showed them
/// (as they were exported) are left alone, so a frame row naming a joint
/// that another sheet renamed keeps its joint.
pub fn plan_rows_since<'a>(ctx: &Ctx<'a>, t: TableId, rows: &[Vec<String>], base: &'a Model) -> Result<PastePlan, String> {
    if t.is_result() {
        return Err("result tables are read-only".into());
    }
    let cols = columns(t);
    let rows: Vec<&Vec<String>> = rows.iter().filter(|r| r.iter().any(|c| !c.trim().is_empty())).collect();
    if rows.is_empty() {
        return Err("the clipboard holds no table rows".into());
    }
    let mut plan = PastePlan::default();
    let (mapping, id_src, data, first_line) =
        match map_columns(rows[0], cols, &ctx.units, &mut plan.report) {
            Some((m, id)) => (m, id.filter(|_| t.has_ids()), &rows[1..], 2),
            None => (
                (0..rows.iter().map(|r| r.len()).max().unwrap_or(0))
                    .map(|k| (k < cols.len()).then_some((k, None)))
                    .collect(),
                None,
                &rows[..],
                1,
            ),
        };
    let source = |col: usize| {
        mapping
            .iter()
            .position(|m| m.as_ref().is_some_and(|(c, _)| *c == col))
    };
    let is_load = t.is_load();
    let key_cols: &[usize] = if is_load { &[0, 1] } else { &[0] };
    // Key columns: every one for loads; the name, unless the rows carry IDs.
    let key_src: Vec<Option<usize>> = key_cols
        .iter()
        .map(|&c| match source(c) {
            None if is_load || id_src.is_none() => Err(format!("the pasted rows need a '{}' column", cols[c].title)),
            s => Ok(s),
        })
        .collect::<Result<_, _>>()?;
    // Value columns in table order (key columns are matched, not set).
    let mut value_cols: Vec<(usize, usize, Option<&str>)> = mapping
        .iter()
        .enumerate()
        .filter_map(|(src, m)| m.as_ref().map(|(c, u)| (*c, src, u.as_deref())))
        .filter(|(c, _, _)| !key_cols.contains(c) && cols[*c].editable())
        .collect();
    value_cols.sort_by_key(|v| v.0);

    let m = ctx.model;
    let base_ctx = (!std::ptr::eq(base, m)).then(|| Ctx::new(base));
    let base_ctx = base_ctx.as_ref().unwrap_or(ctx);
    let mut pending: HashMap<RowKey, usize> = HashMap::new();
    let mut new_names: HashMap<String, usize> = HashMap::new();
    let loads = if is_load {
        load_index(m, t)
    } else {
        HashMap::new()
    };
    let mut used: HashMap<(PatternId, u32), usize> = HashMap::new();
    let mut seen_ids: HashSet<u32> = HashSet::new();
    let auto_named = matches!(t, TableId::Joints | TableId::Frames | TableId::Areas);
    let mut next_number = match t {
        TableId::Joints => m.joints.next_numeric_name(),
        TableId::Frames => m.frames.next_numeric_name(),
        _ => m.areas.next_numeric_name(),
    }
    .parse::<u64>()
    .unwrap_or(1);

    // The row a pasted line updates: in the model, earlier in this paste, or new.
    enum Target {
        Existing(RowKey),
        Pending(usize),
        New,
    }
    for (k, row) in data.iter().enumerate() {
        let line = k + first_line;
        let cell = |src: Option<usize>| src.and_then(|s| row.get(s)).map(String::as_str).unwrap_or("");
        let skip = |report: &mut PasteReport, why: String| {
            report.skipped.push(format!("row {line}: {why}"))
        };
        let mut rename = None;
        let (target, mut obj) = if is_load {
            let Some(pattern) = m.patterns.find(cell(key_src[0]).trim()) else {
                skip(
                    &mut plan.report,
                    format!("there is no load pattern '{}'", cell(key_src[0]).trim()),
                );
                continue;
            };
            // A generator owns every load of its patterns: they are read-only.
            if let Some(owner) = m.pattern_owner(pattern) {
                skip(&mut plan.report, format!("pattern {} is {}", m.patterns.name_of(pattern), owner.read_only_reason(m)));
                continue;
            }
            let target = match load_target(ctx, t, cell(key_src[1])) {
                Ok(x) => x,
                Err(e) => {
                    skip(&mut plan.report, e);
                    continue;
                }
            };
            let n = used.entry((pattern, target)).or_default();
            let existing = loads
                .get(&(pattern, target))
                .and_then(|v| v.get(*n).copied());
            *n += 1;
            match existing {
                Some(key) => (Target::Existing(key), get(m, key).expect("load row")),
                None => (Target::New, new_load(t, pattern, target)),
            }
        } else {
            let raw = cell(key_src[0]).trim().to_string();
            // The object with the row's ID, when it has one in this model.
            let mut id_key = None;
            let id_text = cell(id_src).trim();
            if !id_text.is_empty() {
                let Ok(id) = id_text.parse::<u32>() else {
                    skip(&mut plan.report, format!("the ID '{id_text}' is not a whole number"));
                    continue;
                };
                let note = |report: &mut PasteReport, why: String| report.notes.push(format!("row {line}: {why}"));
                if !seen_ids.insert(id) {
                    // A row copied in the spreadsheet: a new object.
                    note(&mut plan.report, format!("ID {id} is on an earlier row too: matched by name"));
                } else {
                    match ctx.by_id(t, id) {
                        Some(key) => {
                            let current = get(m, key).map(|o| obj_name(m, &o)).unwrap_or_default();
                            match ctx.find(t, &raw).filter(|&other| !raw.is_empty() && other != key) {
                                // The name belongs to another object: rows
                                // from another model; the name decides.
                                Some(_) => note(
                                    &mut plan.report,
                                    format!("ID {id} is '{current}' in this model, not '{raw}': matched by name"),
                                ),
                                None => {
                                    id_key = Some(key);
                                    if !raw.is_empty() && raw != current {
                                        rename = Some(raw.clone());
                                    }
                                }
                            }
                        }
                        None => note(&mut plan.report, format!("there is no ID {id} in {}: matched by name", t.title())),
                    }
                }
            }
            if let Some(key) = id_key {
                match pending.get(&key) {
                    Some(&i) => (Target::Pending(i), op_obj(&plan.ops[i]).clone()),
                    None => (Target::Existing(key), get(m, key).expect("row with an id")),
                }
            } else {
                if raw.is_empty() && !auto_named {
                    skip(&mut plan.report, "the name is empty".into());
                    continue;
                }
                let name = if raw.is_empty() {
                    loop {
                        let n = next_number.to_string();
                        next_number += 1;
                        if ctx.find(t, &n).is_none() && !new_names.contains_key(&n) {
                            break n;
                        }
                    }
                } else {
                    match check_name(&raw) {
                        Ok(n) => n,
                        Err(e) => {
                            skip(&mut plan.report, e);
                            continue;
                        }
                    }
                };
                if let Some(key) = ctx.find(t, &name) {
                    match pending.get(&key) {
                        Some(&i) => (Target::Pending(i), op_obj(&plan.ops[i]).clone()),
                        None => (Target::Existing(key), get(m, key).expect("named row")),
                    }
                } else if let Some(&i) = new_names.get(&name) {
                    (Target::Pending(i), op_obj(&plan.ops[i]).clone())
                } else if !t.can_add() {
                    skip(
                        &mut plan.report,
                        format!(
                            "there is no '{name}' and rows cannot be added to {}",
                            t.title()
                        ),
                    );
                    continue;
                } else {
                    match new_default(ctx, t, Some(name.clone())) {
                        Ok(o) => {
                            new_names.insert(name, plan.ops.len());
                            (Target::New, o)
                        }
                        Err(e) => {
                            skip(&mut plan.report, e);
                            continue;
                        }
                    }
                }
            }
        };
        let key = match target {
            Target::Existing(k) => Some(k),
            Target::Pending(i) => match &plan.ops[i] {
                Op::Put(k, _) => Some(*k),
                Op::Add(_) => None,
            },
            Target::New => None,
        };
        let before = obj.clone();
        let mut error = None;
        if let Some(name) = &rename {
            // Renaming by ID: the name must not be taken by a row this paste adds either.
            match set_cell(ctx, t, key, &mut obj, 0, name, None) {
                Ok(()) if new_names.contains_key(name.as_str()) => error = Some(format!("Name: the name '{name}' is already used")),
                Ok(()) => {}
                Err(e) => error = Some(format!("Name: {e}")),
            }
        }
        // Cells that read as the row showed them before are left alone, so
        // values the table rounds to six digits do not change when pasted back.
        let shown = match target {
            Target::New => None,
            _ => Some(key.and_then(|k| get(base, k)).map_or_else(|| cells(ctx, &obj), |o| cells(base_ctx, &o))),
        };
        for &(col, src, unit) in &value_cols {
            if error.is_some() {
                break;
            }
            let text = cell(Some(src));
            if text.trim().is_empty() {
                continue;
            }
            if unit.is_none() && shown.as_ref().and_then(|s| s.get(col)).is_some_and(|s| same_cell(s, text)) {
                continue;
            }
            if let Err(e) = set_cell(ctx, t, key, &mut obj, col, text, unit) {
                error = Some(format!("{}: {e}", cols[col].title));
            }
        }
        if let Some(e) = error.or_else(|| validate(ctx, &obj).err()) {
            if matches!(target, Target::New) {
                // The name was reserved for this row; release it.
                new_names.retain(|_, i| *i != plan.ops.len());
            }
            skip(&mut plan.report, e);
            continue;
        }
        match target {
            Target::Existing(k) => {
                if obj == before {
                    plan.report.unchanged += 1;
                } else {
                    plan.report.updated += 1;
                    if rename.is_some() {
                        plan.report.renamed += 1;
                    }
                    pending.insert(k, plan.ops.len());
                    plan.ops.push(Op::Put(k, obj));
                }
            }
            Target::Pending(i) => match &mut plan.ops[i] {
                Op::Put(_, o) | Op::Add(o) => *o = obj,
            },
            Target::New => {
                plan.report.added += 1;
                plan.ops.push(Op::Add(obj));
            }
        }
    }
    Ok(plan)
}

/// Two cell texts say the same: equal text, or equal numbers ("1.50" and
/// "1.5", as a spreadsheet writes a number back).
fn same_cell(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim(), b.trim());
    a == b || matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(x), Ok(y)) if x == y)
}

fn op_obj(op: &Op) -> &Obj {
    match op {
        Op::Put(_, o) | Op::Add(o) => o,
    }
}

/// Applies planned operations; returns the keys of the rows changed or added
/// (with true for added rows).
pub fn apply(m: &mut Model, ops: Vec<Op>) -> Vec<(RowKey, bool)> {
    ops.into_iter()
        .map(|op| match op {
            Op::Put(k, o) => {
                put(m, k, o);
                (k, false)
            }
            Op::Add(o) => (insert(m, o), true),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Model {
        templates::portal_frame_2d(1, 6.0, 1, 3.5)
    }

    fn paste(m: &mut Model, t: TableId, text: &str) -> PasteReport {
        let plan = plan_paste(&Ctx::new(m), t, text).unwrap();
        apply(m, plan.ops);
        plan.report
    }

    #[test]
    fn update_add_and_skip_joints() {
        let mut m = model();
        let n = m.joints.len();
        let first = m.joints.values().next().unwrap().name.clone();
        let text = format!(
            "Name\tX (m)\tZ (mm)\tUX\n{first}\t1.5\t250\tYes\nJ100\t9\t3000\tNo\nJ101\tnine\t0\tNo\n\t1\t2\t\n"
        );
        let r = paste(&mut m, TableId::Joints, &text);
        assert_eq!((r.updated, r.added), (1, 2), "{r:?}");
        assert_eq!(r.skipped.len(), 1);
        assert!(
            r.skipped[0].starts_with("row 4: X: 'nine' is not a number"),
            "{:?}",
            r.skipped
        );
        assert_eq!(m.joints.len(), n + 2);
        let j = &m.joints[m.joints.find(&first).unwrap()];
        assert_eq!(j.position[0], 1.5);
        assert!((j.position[2] - 0.25).abs() < 1e-12);
        let new = &m.joints[m.joints.find("J100").unwrap()];
        assert_eq!(new.position, [9.0, 0.0, 3.0]);
        // The unnamed row got the next free numeric name.
        assert!(m.joints.values().any(|j| j.position == [1.0, 0.0, 0.002]));
        assert!(
            r.summary("Joints")
                .starts_with("Pasted into Joints: 1 updated, 2 added, 1 skipped (row 4")
        );
    }

    #[test]
    fn rows_without_header_are_positional() {
        let mut m = model();
        let first = m.joints.values().next().unwrap().name.clone();
        let r = paste(
            &mut m,
            TableId::Joints,
            &format!("{first}\t2\t0\t0\tYes\tYes\tYes\tNo\tNo\tNo\t\n"),
        );
        assert_eq!(r.updated, 1);
        let j = &m.joints[m.joints.find(&first).unwrap()];
        assert_eq!(j.restraint, restraint::PINNED);
        assert_eq!(j.position[0], 2.0);
    }

    #[test]
    fn copied_rows_paste_back_unchanged() {
        let mut m = model();
        let ctx = Ctx::new(&m);
        let rows = build_rows(&ctx, TableId::Frames);
        let headers: Vec<String> = columns(TableId::Frames)
            .iter()
            .map(|c| c.header(&ctx.units))
            .collect();
        let text = super::parse::to_tsv(&headers, rows.iter().map(|r| r.cells.as_slice()));
        let before = m.clone();
        let r = paste(&mut m, TableId::Frames, &text);
        assert_eq!((r.updated, r.added, r.skipped.len()), (0, 0, 0), "{r:?}");
        assert_eq!(r.unchanged, rows.len());
        assert_eq!(m, before);
    }

    #[test]
    fn frames_need_valid_joints() {
        let mut m = model();
        let names: Vec<String> = m.joints.values().map(|j| j.name.clone()).collect();
        let text = format!(
            "Name\tJoint I\tJoint J\tSection\nB1\t{}\t{}\t{}\nB2\t{}\t{}\t\nB3\t{}\tnope\t\n",
            names[0],
            names[1],
            m.sections.values().next().unwrap().name,
            names[0],
            names[0],
            names[0]
        );
        let n = m.frames.len();
        let r = paste(&mut m, TableId::Frames, &text);
        assert_eq!(r.added, 1, "{r:?}");
        assert_eq!(m.frames.len(), n + 1);
        assert!(r.skipped[0].contains("different"));
        assert!(r.skipped[1].contains("no joint 'nope'"));
    }

    #[test]
    fn loads_match_by_pattern_and_object() {
        let mut m = model();
        let pid = m.add_pattern("TEST", PatternType::Other, 0.0);
        let p = "TEST";
        let j = m.joints.iter().nth(2).unwrap();
        let (jid, jn) = (j.0, j.1.name.clone());
        m.add_joint_load(pid, jid, [1.0e3, 0.0, 0.0, 0.0, 0.0, 0.0]);
        let n = m.joint_loads.len();
        let text = format!(
            "Pattern\tJoint\tFX (kN)\tFZ (kN)\n{p}\t{jn}\t5\t-2\n{p}\t{jn}\t7\t\nNOPE\t{jn}\t1\t\n"
        );
        let r = paste(&mut m, TableId::JointLoads, &text);
        assert_eq!((r.updated, r.added, r.skipped.len()), (1, 1, 1), "{r:?}");
        assert_eq!(m.joint_loads.len(), n + 1);
        assert_eq!(m.joint_loads[n - 1].values[0], 5.0e3);
        assert_eq!(m.joint_loads[n - 1].values[2], -2.0e3);
        assert_eq!(m.joint_loads[n].values[0], 7.0e3);
    }

    #[test]
    fn read_only_and_keyless_pastes_fail() {
        let m = model();
        let ctx = Ctx::new(&m);
        assert!(plan_paste(&ctx, TableId::Result(ResultTable::JointReactions), "a\tb").is_err());
        assert!(
            plan_paste(&ctx, TableId::Joints, "X\tY\n1\t2\n")
                .unwrap_err()
                .contains("'Name' column")
        );
        assert!(plan_paste(&ctx, TableId::Joints, "\n\n").is_err());
        let r = plan_paste(&ctx, TableId::Cases, "Name\tType\nNEWCASE\tModal\n")
            .unwrap()
            .report;
        assert!(r.skipped[0].contains("cannot be added"));
    }
}

#[cfg(test)]
mod id_tests {
    use super::*;

    /// A value with more digits than the table shows is not changed by
    /// pasting its row back; an edited cell of the same row is.
    #[test]
    fn unchanged_cells_keep_their_full_precision() {
        let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
        let id = m.joints.first_id().unwrap();
        m.joints.get_mut(id).unwrap().position[0] = std::f64::consts::PI;
        let ctx = Ctx::new(&m);
        let row = cells(&ctx, &get(&m, RowKey::Joint(id)).unwrap());
        assert_eq!(row[1], "3.14159");
        let text = format!("Name	X (m)	Z (m)
{}	3.14159	7.25
", row[0]);
        let r = paste(&mut m, TableId::Joints, &text);
        assert_eq!(r.updated, 1, "{r:?}");
        assert_eq!(m.joints[id].position[0], std::f64::consts::PI);
        assert_eq!(m.joints[id].position[2], 7.25);
        assert!(same_cell("1.50", "1.5") && !same_cell("1.5", "1.6") && same_cell(" a ", "a"));
    }

    fn paste(m: &mut Model, t: TableId, text: &str) -> PasteReport {
        let plan = plan_paste(&Ctx::new(m), t, text).unwrap();
        apply(m, plan.ops);
        plan.report
    }

    /// A renamed row with its ID updates (and renames) its object instead of
    /// adding a new one: the trap of name-keyed round trips.
    #[test]
    fn rows_with_ids_rename_their_objects() {
        let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
        let (id, j) = m.joints.iter().next().map(|(id, j)| (id, j.name.clone())).unwrap();
        let n = m.joints.len();
        let text = format!("ID\tName\tX (m)\n{}\tJ-new\t1.5\n", id.0);
        let r = paste(&mut m, TableId::Joints, &text);
        assert_eq!((r.updated, r.added, r.renamed), (1, 0, 1), "{r:?}");
        assert_eq!(m.joints.len(), n);
        assert_eq!(m.joints[id].name, "J-new");
        assert_eq!(m.joints[id].position[0], 1.5);
        assert!(m.joints.find(&j).is_none());
        assert!(r.summary("Joints").contains("(1 renamed)"));
        // Without a name column the ID alone finds the row.
        let r = paste(&mut m, TableId::Joints, &format!("ID\tZ (m)\n{}\t2\n", id.0));
        assert_eq!(r.updated, 1, "{r:?}");
        assert_eq!(m.joints[id].position[2], 2.0);
    }

    #[test]
    fn foreign_or_repeated_ids_fall_back_to_names() {
        let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
        let ids: Vec<JointId> = m.joints.ids().collect();
        let (a, b) = (m.joints[ids[0]].name.clone(), m.joints[ids[1]].name.clone());
        let n = m.joints.len();
        // ID 9999 does not exist: matched by name. ids[0] with b's name: b decides.
        // ids[1] a second time (a row copied in the spreadsheet): a new joint.
        let text = format!(
            "ID\tName\tX (m)\n9999\t{a}\t1\n{}\t{b}\t2\n{}\tNEW\t3\n{}\tNEW2\t4\n",
            ids[0].0, ids[1].0, ids[1].0
        );
        let r = paste(&mut m, TableId::Joints, &text);
        // Row 4 updates the joint row 3 matched (one change each).
        assert_eq!((r.updated, r.added), (2, 1), "{r:?}");
        assert_eq!(r.notes.len(), 3, "{r:?}");
        assert!(r.notes[0].contains("no ID 9999"));
        assert!(r.notes[1].contains("matched by name"));
        assert_eq!(m.joints.len(), n + 1);
        assert_eq!(m.joints[ids[0]].position[0], 1.0);
        assert_eq!(m.joints[ids[1]].position[0], 3.0);
        assert_eq!(m.joints[ids[1]].name, "NEW");
        assert_eq!(m.joints[m.joints.find("NEW2").unwrap()].position[0], 4.0);
        // A bad ID skips the row.
        let r = paste(&mut m, TableId::Joints, "ID\tName\tX (m)\nabc\tX1\t1\n");
        assert!(r.skipped[0].contains("not a whole number"), "{r:?}");
    }

    /// Renaming two objects onto one name fails for the second.
    #[test]
    fn renames_by_id_keep_names_unique() {
        let mut m = templates::portal_frame_2d(1, 6.0, 1, 3.5);
        let mat: Vec<MaterialId> = m.materials.ids().collect();
        let first = m.materials[mat[0]].name.clone();
        let text = format!("ID\tName\n{}\tSTEEL-A\n", mat[0].0);
        let r = paste(&mut m, TableId::Materials, &text);
        assert_eq!(r.renamed, 1, "{r:?}");
        assert_eq!(m.materials[mat[0]].name, "STEEL-A");
        assert!(m.materials.find(&first).is_none());
        // Every frame still uses its section and material (ids, not names).
        assert!(keystone_core::check::check(&m, &Default::default()).iter().all(|i| i.severity != keystone_core::check::Severity::Error));
    }
}
