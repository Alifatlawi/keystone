//! Front and model chapters: design basis, model summary with its drawing,
//! materials, sections, supports, load patterns, load cases and
//! combinations. The texts and tables of the design criteria record are
//! reused, with the units moved from the cells into the column headers.

use super::{Ctx, lines_to_blocks};
use crate::doc::{Block, Chapter, Table};
use keystone_core::model::terms::TermKind;
use keystone_core::{ChapterSettings, Named, Quantity};
use keystone_session::review::basis::BasisSection;

/// A design-criteria table with units moved into the headers.
pub(crate) fn basis_table(caption: &str, (headers, rows): &(Vec<String>, Vec<Vec<String>>)) -> Table {
    let mut t = Table::new(caption, headers.clone());
    t.rows = rows.clone();
    units_to_headers(&mut t);
    t
}

/// When every filled cell of a column ends in the same unit ("12.5 kN"),
/// the unit moves to the header ("Fx (kN)") and the cells keep the numbers.
pub(crate) fn units_to_headers(t: &mut Table) {
    for c in 0..t.headers.len() {
        let mut unit: Option<String> = None;
        let mut ok = true;
        let mut any = false;
        for row in &t.rows {
            let Some(cell) = row.get(c) else { continue };
            if cell.is_empty() || cell == "-" {
                continue;
            }
            match cell.split_once(' ') {
                Some((n, u)) if crate::doc::is_number(n) && !u.is_empty() && !u.contains(' ') => {
                    any = true;
                    if unit.get_or_insert_with(|| u.to_string()) != u {
                        ok = false;
                    }
                }
                _ => ok = false,
            }
        }
        if !(ok && any) {
            continue;
        }
        let unit = super::pretty_unit(&unit.unwrap());
        t.headers[c] = format!("{} ({unit})", t.headers[c]);
        for row in &mut t.rows {
            if let Some(cell) = row.get_mut(c) {
                if let Some((n, _)) = cell.split_once(' ') {
                    *cell = n.to_string();
                }
            }
        }
    }
}

fn add_section(c: &mut Chapter, s: &BasisSection, caption: &str, with_heading: bool) {
    if with_heading {
        let title = s.heading.split_once(". ").map_or(s.heading.as_str(), |(_, t)| t);
        c.heading(title);
    }
    c.blocks.extend(lines_to_blocks(&s.lines));
    if let Some(t) = &s.table {
        c.table(basis_table(caption, t));
    }
}

/// Codes and standards, units, mass source, analysis options, design
/// settings and assumptions.
pub(crate) fn design_basis(ctx: &Ctx, c: &mut Chapter) {
    let basis = ctx.basis();
    for name in ["Codes and standards", "Units", "Mass source", "Analysis options and solver", "Design settings", "Assumptions"] {
        if let Some(s) = basis.section(name) {
            let mut s = s.clone();
            for line in &mut s.lines {
                if let Some((k, v)) = line.split_once(": ") {
                    *line = format!("{k}: {}", super::shorten_list(v, "see the chapter Load combinations"));
                }
            }
            add_section(c, &s, name, true);
        }
    }
    let sign = format!(
        "Sign conventions: global axes X, Y, Z with Z up; displacements and reactions positive along the global axes; member forces in the member's local axes ({}), axial force positive in tension.",
        ctx.naming.forces().join(", ")
    );
    c.note(sign);
}

/// One section of the design criteria record without its heading.
pub(crate) fn basis_section(ctx: &Ctx, c: &mut Chapter, name: &str) {
    if let Some(s) = ctx.basis().section(name) {
        add_section(c, s, name, false);
    }
}

/// Counts, extent and the drawing of the model, and the geometry notes.
pub(crate) fn summary(ctx: &Ctx, c: &mut Chapter) {
    let m = ctx.model;
    let mut rows = vec![("Model".to_string(), m.title.clone())];
    let count = |n: usize, what: &str| (what.to_string(), n.to_string());
    rows.push(count(m.joints.len(), ctx.naming.object("Joints")));
    rows.push(count(m.frames.len(), ctx.naming.object("Frames")));
    if !m.areas.is_empty() {
        rows.push(count(m.areas.len(), ctx.naming.object("Areas")));
    }
    if !m.storeys.is_empty() {
        rows.push(count(m.storeys.len(), "Storeys"));
    }
    rows.push(count(m.patterns.len(), "Load patterns"));
    rows.push(count(m.cases.len(), "Load cases"));
    rows.push(count(m.combos.len(), "Load combinations"));
    if let Some((lo, hi)) = extent(m) {
        let l = |v: f64| ctx.fmt(Quantity::Length, v);
        rows.push((
            "Extent X × Y × Z".to_string(),
            format!("{} × {} × {} {}", l(hi[0] - lo[0]), l(hi[1] - lo[1]), l(hi[2] - lo[2]), ctx.unit(Quantity::Length)),
        ));
    }
    rows.push(("Display units".to_string(), ctx.units.to_string()));
    c.key_values(rows);
    if let Some(fig) = super::figure::model_figure(m) {
        c.blocks.push(Block::Figure(fig));
    }
    if let Some(s) = ctx.basis().section("Geometry, supports and constraints") {
        c.heading("Geometry, supports and constraints");
        c.blocks.extend(lines_to_blocks(&s.lines));
    }
}

fn extent(m: &keystone_core::Model) -> Option<([f64; 3], [f64; 3])> {
    let mut it = m.joints.values().map(|j| j.position);
    let first = it.next()?;
    Some(it.fold((first, first), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])], [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])])))
}

/// Frame sections with their properties in section units, then the shell
/// sections of the design criteria record.
pub(crate) fn sections(ctx: &Ctx, c: &mut Chapter) {
    let m = ctx.model;
    if !m.sections.is_empty() {
        let n = |s: &'static str| ctx.naming.term(TermKind::Section, s);
        let (a, i) = (ctx.unit(Quantity::SectionArea), ctx.unit(Quantity::Inertia));
        let headers = vec![
            "Section".to_string(),
            "Material".into(),
            "Shape".into(),
            format!("{} ({a})", n("A")),
            format!("{} ({i})", n("I33")),
            format!("{} ({i})", n("I22")),
            format!("{} ({i})", n("J")),
            format!("{} ({})", n("S33"), ctx.unit(Quantity::SectionModulus)),
            ctx.naming.object("Frames").to_string(),
        ];
        let mut t = Table::new("Frame sections", headers);
        for (sid, s) in m.sections.iter() {
            let p = s.properties();
            let used = m.frames.values().filter(|f| f.section == sid).count();
            t.row(vec![
                s.name.clone(),
                m.materials.name_of(s.material).to_string(),
                if s.is_tapered() { format!("{} (tapered)", s.shape.kind_label()) } else { s.shape.kind_label().to_string() },
                ctx.fmt(Quantity::SectionArea, p.area),
                ctx.fmt(Quantity::Inertia, p.i33),
                ctx.fmt(Quantity::Inertia, p.i22),
                ctx.fmt(Quantity::Inertia, p.torsion),
                ctx.fmt(Quantity::SectionModulus, p.s33),
                used.to_string(),
            ]);
        }
        c.table(t);
        if m.sections.values().any(|s| s.modifiers != keystone_core::PropertyModifiers::default()) {
            if let Some(s) = ctx.basis().section("Sections") {
                if let Some((h, rows)) = &s.table {
                    // The modifiers column of the record.
                    if let Some(k) = h.iter().position(|x| x == "Modifiers") {
                        let mut t = Table::new("Section property modifiers", vec!["Section".into(), "Modifiers".into()]);
                        for r in rows.iter().filter(|r| r.get(k).is_some_and(|v| v != "-")) {
                            t.row(vec![r[0].clone(), r[k].clone()]);
                        }
                        c.table(t);
                    }
                }
            }
        }
    }
    if let Some(s) = ctx.basis().section("Sections") {
        if !s.lines.is_empty() {
            c.heading("Shell sections");
            c.blocks.extend(lines_to_blocks(&s.lines));
        }
    }
}

/// Supported joints: position, restrained directions, springs, type.
pub(crate) fn supports(ctx: &Ctx, ch: &ChapterSettings, c: &mut Chapter) {
    let m = ctx.model;
    let filter = ctx.group_filter(ch, c);
    let l = ctx.unit(Quantity::Length);
    let dofs = ctx.naming.global_dofs();
    let mut t = Table::new(
        "Supported joints",
        vec![ctx.naming.object("Joint").to_string(), format!("X ({l})"), format!("Y ({l})"), format!("Z ({l})"), "Restrained".into(), "Springs".into(), "Support type".into()],
    );
    for (id, j) in m.joints.iter() {
        if !j.is_supported() || filter.as_ref().is_some_and(|f| !f.joint_ids.contains(&id)) {
            continue;
        }
        let restrained: Vec<&str> = (0..6).filter(|&k| j.restraint[k]).map(|k| dofs[k]).collect();
        let restrained = match restrained.len() {
            6 => "all (fixed)".to_string(),
            0 => "-".to_string(),
            _ => restrained.join(" "),
        };
        let springs: Vec<String> = (0..6)
            .filter(|&k| j.spring[k] > 0.0)
            .map(|k| {
                let q = if k < 3 { Quantity::TranslationalStiffness } else { Quantity::RotationalStiffness };
                format!("{} {} {}", dofs[k], ctx.fmt(q, j.spring[k]), ctx.unit(q))
            })
            .collect();
        let local = if j.rotation().is_some() { " (local axes)" } else { "" };
        t.row(vec![
            j.name().to_string(),
            ctx.fmt(Quantity::Length, j.position[0]),
            ctx.fmt(Quantity::Length, j.position[1]),
            ctx.fmt(Quantity::Length, j.position[2]),
            format!("{restrained}{local}"),
            if springs.is_empty() { "-".into() } else { springs.join(", ") },
            j.support.and_then(|s| m.support_types.get(s)).map_or("-".to_string(), |s| s.name().to_string()),
        ]);
    }
    c.table(t);
    let released = m.frames.values().filter(|f| f.releases.i.iter().chain(&f.releases.j).any(|&r| r)).count();
    if released > 0 {
        c.note(format!("{released} {} have end releases (hinges).", ctx.naming.object("Frames").to_lowercase()));
    }
}

/// The load patterns with their totals, and the floor load areas.
pub(crate) fn load_patterns(ctx: &Ctx, c: &mut Chapter) {
    basis_section(ctx, c, "Load patterns");
    if let Some(s) = ctx.basis().section("Floor load areas") {
        c.heading("Floor load areas");
        add_section(c, s, "Floor load areas", false);
    }
    let m = ctx.model;
    let mut kinds = Vec::new();
    if m.seismic.is_some() {
        kinds.push("seismic");
    }
    if m.wind.is_some() {
        kinds.push("wind");
    }
    if m.snow.is_some() {
        kinds.push("snow");
    }
    if m.earth.is_some() {
        kinds.push("earth and water pressure");
    }
    if !kinds.is_empty() {
        c.note(format!("Generated loads in this model: {} (their definitions are saved with the model).", kinds.join(", ")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_move_into_headers_only_when_every_cell_has_the_same_unit() {
        let mut t = Table::new("T", vec!["Name".into(), "E".into(), "Mixed".into()]);
        t.row(vec!["S355".into(), "210000.0 MPa".into(), "1 kN".into()]);
        t.row(vec!["C30".into(), "-".into(), "2 m".into()]);
        units_to_headers(&mut t);
        assert_eq!(t.headers, vec!["Name", "E (MPa)", "Mixed"]);
        assert_eq!(t.rows[0][1], "210000.0");
        assert_eq!(t.rows[1][1], "-");
        assert_eq!(t.rows[0][2], "1 kN");
    }
}
