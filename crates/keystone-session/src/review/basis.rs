//! "Design criteria and assumptions": the statement of design criteria and
//! assumptions the Massachusetts review guide asks the engineer of record to
//! supply, and the "inputs and assumptions" record of the IStructE
//! calculation-model certificate (`docs/research/verified-facts.md` §4),
//! generated from the model: codes and editions, units, materials, sections,
//! supports, load patterns, cases and combinations, mass source, analysis
//! options and solver, design settings, and the modelling assumptions
//! Keystone makes. It starts the calculation package (roadmap W2).

use super::format::{num, percent, quantity};
use super::loads::{LoadContext, polygon};
use crate::Session;
use keystone_core::seismic::SeismicCode;
use keystone_core::{AnalysisOptions, ComboType, EquationSolver, LoadCaseKind, Model, Quantity, ResultSource, TimeHistoryMethod};

/// A table: header row and body rows.
pub type Table = (Vec<String>, Vec<Vec<String>>);

/// One numbered section of the record.
#[derive(Debug, Clone, PartialEq)]
pub struct BasisSection {
    pub heading: String,
    pub lines: Vec<String>,
    pub table: Option<Table>,
}

/// The design criteria and assumptions of a model.
#[derive(Debug, Clone, PartialEq)]
pub struct DesignBasis {
    pub title: String,
    pub sections: Vec<BasisSection>,
}

impl DesignBasis {
    pub fn section(&self, heading: &str) -> Option<&BasisSection> {
        self.sections.iter().find(|s| s.heading.ends_with(heading))
    }

    pub fn to_markdown(&self) -> String {
        let esc = |s: &str| s.replace('|', "\\|");
        let mut out = format!("# Design criteria and assumptions: {}\n\n", self.title);
        for s in &self.sections {
            out.push_str(&format!("## {}\n\n", s.heading));
            for l in &s.lines {
                out.push_str(&format!("- {l}\n"));
            }
            if !s.lines.is_empty() {
                out.push('\n');
            }
            if let Some((head, rows)) = &s.table {
                out.push_str(&format!("| {} |\n", head.iter().map(|h| esc(h)).collect::<Vec<_>>().join(" | ")));
                out.push_str(&format!("|{}\n", "---|".repeat(head.len())));
                for r in rows {
                    out.push_str(&format!("| {} |\n", r.iter().map(|c| esc(c)).collect::<Vec<_>>().join(" | ")));
                }
                out.push('\n');
            }
        }
        out
    }

    pub fn to_text(&self) -> String {
        let mut out = format!("Design criteria and assumptions: {}\n", self.title);
        for s in &self.sections {
            out.push_str(&format!("\n{}\n", s.heading));
            for l in &s.lines {
                out.push_str(&format!("  - {l}\n"));
            }
            if let Some((head, rows)) = &s.table {
                let widths: Vec<usize> = (0..head.len())
                    .map(|c| rows.iter().map(|r| r.get(c).map_or(0, |x| x.chars().count())).chain([head[c].chars().count()]).max().unwrap_or(0))
                    .collect();
                let line = |cells: &[String]| {
                    cells.iter().zip(&widths).map(|(c, w)| format!("{c:<w$}")).collect::<Vec<_>>().join("  ").trim_end().to_string()
                };
                out.push_str(&format!("  {}\n", line(head)));
                for r in rows {
                    out.push_str(&format!("  {}\n", line(r)));
                }
            }
        }
        out
    }
}

fn section(heading: String, lines: Vec<String>, table: Option<Table>) -> BasisSection {
    BasisSection { heading, lines, table }
}

fn strings<const N: usize>(a: [&str; N]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

fn dofs_label(o: &AnalysisOptions) -> String {
    let names = ["UX", "UY", "UZ", "RX", "RY", "RZ"];
    let active: Vec<&str> = (0..6).filter(|&d| o.active_dofs[d]).map(|d| names[d]).collect();
    let kind = match o.active_dofs {
        AnalysisOptions::SPACE_FRAME => "space frame",
        AnalysisOptions::PLANE_FRAME_XZ => "plane frame in XZ",
        AnalysisOptions::PLANE_GRID_XY => "plane grid in XY",
        AnalysisOptions::SPACE_TRUSS => "space truss",
        _ => "custom",
    };
    format!("{kind} ({})", active.join(", "))
}

fn factors(model: &Model, loads: &[keystone_core::PatternFactor]) -> String {
    loads.iter().map(|p| format!("{} × {}", num(p.factor), model.patterns.name_of(p.pattern))).collect::<Vec<_>>().join(" + ")
}

pub(super) fn build(session: &Session) -> DesignBasis {
    let model = &session.model;
    let u = &model.display_units;
    let ctx = LoadContext::new(model);
    let mut s = Vec::new();
    let mut n = 0;
    let mut heading = |t: &str| {
        n += 1;
        format!("{n}. {t}")
    };

    // Codes and standards.
    let profile = session.design.code_profile();
    let mut lines: Vec<String> = profile
        .entries
        .iter()
        .map(|e| if e.title().is_empty() { format!("{}: {}", e.design, e.label) } else { format!("{}: {} ({})", e.design, e.label, e.title()) })
        .collect();
    lines.extend(profile.warnings().into_iter().map(|w| format!("Note: {}", w.message)));
    if let Some(def) = &model.seismic {
        lines.push(match &def.code {
            SeismicCode::Asce7_22(p) => format!(
                "Seismic loads: ASCE 7-22 equivalent lateral force procedure (12.8); SDS = {}, SD1 = {}, R = {}, Cd = {}, Ω0 = {}, ρ = {}, risk category {}",
                num(p.sds),
                num(p.sd1),
                num(p.r),
                num(p.cd),
                num(p.omega0),
                num(p.rho),
                p.risk.label()
            ),
            SeismicCode::En1998_1(p) => format!(
                "Seismic loads: EN 1998-1 lateral force method (4.3.3.2); agR = {} g, γI = {}, ground type {}, spectrum type {}, q = {}",
                num(p.agr),
                num(p.gamma_i),
                p.soil.label(),
                p.spectrum_type,
                num(p.q)
            ),
            SeismicCode::UserCoefficient(p) => format!(
                "Seismic loads: user coefficient V = C·W (C = {} in X, {} in Y; height exponent k = {} / {}), worked out by the engineer",
                num(p.c[0]),
                num(p.c[1]),
                num(p.k[0]),
                num(p.k[1])
            ),
            SeismicCode::UserForces(p) => format!("Seismic loads: storey forces given by the engineer ({} storeys)", p.rows.len()),
        });
    }
    if let Some(def) = &model.wind {
        lines.push(format!("Wind loads: {} (main wind force resisting system, storey forces; parameters in the wind load trace)", def.code.label()));
    }
    for p in model.patterns.values() {
        if let Some(nl) = p.notional {
            lines.push(format!(
                "Notional loads (AISC 360-16 C2.2b): pattern {} = {} × the gravity load of {} in {}",
                p.name,
                num(nl.ratio),
                model.patterns.name_of(nl.gravity),
                nl.direction.label()
            ));
        }
    }
    if let Some(d) = model.options.p_delta.as_ref().and_then(|p| p.direct_analysis) {
        lines.push(format!("Stability design: AISC 360-16 Chapter C direct analysis method ({}, {})", d.tau_b.label(), if d.asd { "ASD, α = 1.6" } else { "LRFD, α = 1.0" }));
    }
    lines.push("Load combinations: as defined in section 9 (the code they follow is the engineer's choice).".into());
    s.push(section(heading("Codes and standards"), lines, None));

    // Units.
    s.push(section(
        heading("Units"),
        vec![format!("Values in this record are in {u} (stresses in {}). The model is stored in SI units.", u.label(Quantity::Stress))],
        None,
    ));

    // Materials.
    let rows = model
        .materials
        .values()
        .map(|m| {
            vec![
                m.name.clone(),
                m.kind.label().into(),
                quantity(u, Quantity::Stress, m.e),
                num(m.nu),
                quantity(u, Quantity::UnitWeight, m.unit_weight),
                format!("{} kg/m³", num(m.unit_mass)),
                if m.fy > 0.0 { quantity(u, Quantity::Stress, m.fy) } else { "-".into() },
                if m.fu > 0.0 { quantity(u, Quantity::Stress, m.fu) } else { "-".into() },
                if m.fc > 0.0 { quantity(u, Quantity::Stress, m.fc) } else { "-".into() },
            ]
        })
        .collect();
    s.push(section(
        heading("Materials"),
        vec![],
        Some((strings(["Material", "Type", "E", "ν", "Unit weight", "Mass density", "fy", "fu", "f'c"]), rows)),
    ));

    // Sections.
    let used = |sid| model.frames.values().filter(|f| f.section == sid).count();
    let rows: Vec<Vec<String>> = model
        .sections
        .iter()
        .map(|(sid, x)| {
            let p = x.properties();
            let m = x.modifiers;
            let mods = if m == keystone_core::PropertyModifiers::default() {
                "-".to_string()
            } else {
                format!("A {}, I33 {}, I22 {}, J {}, mass {}, weight {}", num(m.area), num(m.i33), num(m.i22), num(m.torsion), num(m.mass), num(m.weight))
            };
            vec![
                x.name.clone(),
                model.materials.name_of(x.material).into(),
                x.shape.kind_label().into(),
                quantity(u, Quantity::Area, p.area),
                quantity(u, Quantity::Inertia, p.i33),
                quantity(u, Quantity::Inertia, p.i22),
                mods,
                used(sid).to_string(),
            ]
        })
        .collect();
    let mut table = Some((strings(["Section", "Material", "Shape", "A", "I33", "I22", "Modifiers", "Frames"]), rows));
    let mut lines = Vec::new();
    for (sid, x) in model.shell_sections.iter() {
        let count = model.areas.values().filter(|a| a.section == sid).count();
        lines.push(format!(
            "Shell section {}: {} {}, t = {}, membrane modifier {}, bending modifier {} ({count} areas)",
            x.name,
            model.materials.name_of(x.material),
            x.kind.label().to_lowercase(),
            quantity(u, Quantity::Length, x.thickness),
            num(x.membrane_modifier),
            num(x.bending_modifier)
        ));
        if let (Some(r), Some(m)) = (&x.ribs, model.materials.get(x.material)) {
            let spacing = if r.is_waffle() {
                format!("{} × {}", quantity(u, Quantity::Length, r.spacing), quantity(u, Quantity::Length, r.spacing_2()))
            } else {
                quantity(u, Quantity::Length, r.spacing)
            };
            lines.push(format!(
                "  {}: topping {}, ribs {} deep, {} wide (top) / {} (bottom) at {spacing}; self-weight {} per area (orthotropic stiffness from one rib module)",
                r.kind.label(),
                quantity(u, Quantity::Length, x.thickness),
                quantity(u, Quantity::Length, r.rib_depth),
                quantity(u, Quantity::Length, r.width_top),
                quantity(u, Quantity::Length, r.width_bottom),
                quantity(u, Quantity::Pressure, x.weight_per_area(m)),
            ));
        }
    }
    if model.sections.is_empty() {
        table = None;
    }
    s.push(section(heading("Sections"), lines, table));

    // Geometry, supports and constraints.
    let supported = model.joints.values().filter(|j| j.is_supported()).count();
    let springs = model.joints.values().filter(|j| j.spring.iter().any(|&k| k > 0.0)).count();
    let mut lines = vec![
        format!("{} joints, {} frames, {} areas, {} floor load areas", model.joints.len(), model.frames.len(), model.areas.len(), model.load_areas.len()),
        format!("{supported} supported joint(s), {springs} with springs"),
    ];
    if !model.diaphragms.is_empty() {
        let members = model.joints.values().filter(|j| j.diaphragm.is_some()).count();
        lines.push(format!("{} rigid floor diaphragm(s) constraining UX, UY and RZ of {members} joint(s)", model.diaphragms.len()));
    }
    if !model.constraints.is_empty() {
        let kinds: Vec<String> = model
            .constraints
            .iter()
            .map(|(id, c)| format!("{} ({}, {} joints)", c.name, c.kind.describe(), model.constraint_joints(id).len()))
            .collect();
        lines.push(format!("{} joint constraint(s): {}", model.constraints.len(), kinds.join("; ")));
    }
    let line_springs = model.frames.values().filter(|f| f.line_spring.is_some_and(|s| !s.is_zero())).count();
    if line_springs > 0 {
        lines.push(format!("{line_springs} frame(s) on line springs (elastic foundation per unit length)"));
    }
    let area_springs = model.areas.values().filter(|a| a.springs.is_some_and(|s| !s.is_zero())).count();
    if area_springs > 0 {
        lines.push(format!("{area_springs} area(s) on area springs (elastic foundation per unit area)"));
    }
    let released = model.frames.values().filter(|f| f.releases.i.iter().chain(&f.releases.j).any(|&r| r)).count();
    if released > 0 {
        lines.push(format!("{released} frame(s) with end releases"));
    }
    let offsets = model.frames.values().filter(|f| f.offsets.i > 0.0 || f.offsets.j > 0.0).count();
    if offsets > 0 {
        lines.push(format!("{offsets} frame(s) with rigid end offsets"));
    }
    let eccentric = model.frames.values().filter(|f| f.insertion.is_eccentric() && f.insertion.transform_stiffness).count();
    if eccentric > 0 {
        lines.push(format!("{eccentric} frame(s) connected eccentrically (insertion point or joint offsets, rigid links)"));
    }
    let modified = model.frames.values().filter(|f| f.modifiers.is_some()).count() + model.areas.values().filter(|a| a.modifiers.is_some()).count();
    if modified > 0 {
        lines.push(format!("{modified} frame(s) and area(s) with assigned property modifiers"));
    }
    let rotated = model.joints.values().filter(|j| j.rotation().is_some()).count();
    if rotated > 0 {
        lines.push(format!("{rotated} joint(s) with local axes (supports and springs along them)"));
    }
    if ctx.floor_area > 0.0 {
        lines.push(format!("Floor area {} on {} level(s)", quantity(u, Quantity::Area, ctx.floor_area), ctx.floor_levels));
    }
    s.push(section(heading("Geometry, supports and constraints"), lines, None));

    // Load patterns.
    let rows = model
        .patterns
        .iter()
        .map(|(pid, p)| {
            let r = &ctx.patterns[&pid];
            let mut notes = Vec::new();
            if model.seismic.as_ref().is_some_and(|s| s.patterns.contains(&pid)) {
                notes.push("generated seismic loads".to_string());
            }
            if model.wind.as_ref().is_some_and(|s| s.patterns.contains(&pid)) {
                notes.push("generated wind loads".to_string());
            }
            if model.frame_loads.iter().any(|l| l.pattern == pid && l.generated.is_some()) || model.joint_loads.iter().any(|l| l.pattern == pid && l.generated.is_some()) {
                notes.push("includes floor load areas".into());
            }
            if p.notional.is_some() {
                notes.push("notional".into());
            }
            vec![
                p.name.clone(),
                p.kind.label().into(),
                num(p.self_weight),
                quantity(u, Quantity::Force, r.gravity()),
                quantity(u, Quantity::Force, r.force[0]),
                quantity(u, Quantity::Force, r.force[1]),
                notes.join(", "),
            ]
        })
        .collect();
    s.push(section(
        heading("Load patterns"),
        vec!["Totals are the resultants of each pattern's loads (gravity positive downward), summed from the load definitions.".into()],
        Some((strings(["Pattern", "Type", "Self weight ×", "Gravity", "Fx", "Fy", "Notes"]), rows)),
    ));
    if !model.load_areas.is_empty() {
        let rows = model
            .load_areas
            .values()
            .map(|la| {
                let pts: Vec<[f64; 3]> = la.joints.iter().filter_map(|&j| model.joints.get(j).map(|x| [x.position[0], x.position[1], 0.0])).collect();
                let loads = la
                    .loads
                    .iter()
                    .map(|l| format!("{} {} ({})", model.patterns.name_of(l.pattern), quantity(u, Quantity::Pressure, l.value), l.direction.label()))
                    .collect::<Vec<_>>()
                    .join("; ");
                vec![la.name.clone(), la.distribution.label(), quantity(u, Quantity::Area, polygon(&pts).0), loads]
            })
            .collect();
        s.push(section(heading("Floor load areas"), vec![], Some((strings(["Load area", "Distribution", "Plan area", "Loads"]), rows))));
    }

    // Load cases.
    let rows = model
        .cases
        .values()
        .map(|c| {
            let detail = match &c.kind {
                LoadCaseKind::LinearStatic { loads, use_pdelta } => {
                    format!("{}{}", factors(model, loads), if *use_pdelta { " (P-Delta stiffness)" } else { "" })
                }
                LoadCaseKind::Modal { modes, use_pdelta, target } => {
                    let count = match target {
                        None => format!("{modes} modes"),
                        Some(t) => format!(
                            "modes until {} of the mass in {} (at most {modes})",
                            percent(t.ratio),
                            ["X", "Y", "Z"].iter().zip(t.directions).filter(|(_, on)| *on).map(|(d, _)| *d).collect::<Vec<_>>().join(", ")
                        ),
                    };
                    format!("{count}{}", if *use_pdelta { " (P-Delta stiffness)" } else { "" })
                }
                LoadCaseKind::ResponseSpectrum { modal_case, loads, modal_combination, directional_combination, damping, rules } => format!(
                    "modes of {}; {} directions; {}, {}; damping {}{}{}",
                    model.cases.name_of(*modal_case),
                    loads.len(),
                    modal_combination.label(),
                    directional_combination.label(),
                    percent(*damping),
                    match &rules.scaling {
                        Some(s) => format!("; scaled to {} of the static base shear where below it", percent(s.ratio)),
                        None => String::new(),
                    },
                    if rules.torsion { "; accidental torsion of the seismic loads added" } else { "" }
                ),
                LoadCaseKind::LinearTimeHistory { method, steps, dt, .. } => {
                    let m = match method {
                        TimeHistoryMethod::ModalSuperposition { modal_case, damping } => {
                            format!("modal superposition on {}, damping {}", model.cases.name_of(*modal_case), percent(*damping))
                        }
                        TimeHistoryMethod::DirectIntegration { .. } => "direct integration (Newmark)".into(),
                    };
                    format!("{m}; {steps} steps of {} s", num(*dt))
                }
            };
            let mut detail = detail;
            if !c.description.is_empty() {
                detail = format!("{}: {detail}", c.description);
            }
            if !c.solve {
                detail.push_str(" (not analysed on its own)");
            }
            vec![c.name.clone(), c.type_label().into(), detail]
        })
        .collect();
    s.push(section(heading("Load cases"), vec![], Some((strings(["Case", "Type", "Definition"]), rows))));

    // Combinations.
    let rows: Vec<Vec<String>> = model
        .combos
        .values()
        .map(|c| {
            let items = c.items.iter().map(|i| format!("{} × {}", num(i.factor), model.source_name(i.source))).collect::<Vec<_>>().join(" + ");
            vec![c.name.clone(), c.kind.label().into(), items]
        })
        .collect();
    let lines = if rows.is_empty() { vec!["No load combinations are defined.".to_string()] } else { vec![] };
    let envelopes = model.combos.values().filter(|c| c.kind == ComboType::Envelope).count();
    let mut lines = lines;
    if envelopes > 0 {
        lines.push(format!("{envelopes} envelope(s) of the combinations above."));
    }
    s.push(section(heading("Load combinations"), lines, (!rows.is_empty()).then(|| (strings(["Combination", "Type", "Items"]), rows))));

    // Mass source.
    let ms = &model.options.mass_source;
    let mut lines = vec![
        format!("Element self mass: {}", if ms.element_self_mass { "included" } else { "not included" }),
        format!("Additional joint masses: {}", if ms.joint_mass { "included" } else { "not included" }),
    ];
    let mass_patterns = ms.pattern_factors(model);
    if let Some(p) = &ms.preset {
        lines.push(format!("Load patterns converted to mass by {}", p.label()));
    }
    if !mass_patterns.is_empty() {
        lines.push(format!(
            "Gravity loads converted to mass: {}{}",
            factors(model, &mass_patterns),
            if ms.pattern_self_weight { "" } else { " (applied loads only; their self weight is the element self mass)" }
        ));
    }
    if let Some(m) = ctx.total_mass() {
        lines.push(format!("Total mass × g = {}", quantity(u, Quantity::Force, super::loads::weight(m))));
    }
    s.push(section(heading("Mass source"), lines, None));

    // Analysis options and solver.
    let o = &model.options;
    let mut lines = vec![
        format!("Analysis: linear elastic, small displacements; degrees of freedom: {}", dofs_label(o)),
        format!("Frames split at connected joints for the analysis: {}", if o.auto_mesh_frames { "yes" } else { "no" }),
        format!("Output stations per frame: at least {}", o.output_stations),
        format!(
            "Equation solver: {} ({})",
            o.equation_solver.label(),
            match o.equation_solver {
                EquationSolver::Auto => "skyline LDL^T below 1,000 equations, sparse supernodal LDL^T above",
                EquationSolver::Skyline => "skyline LDL^T with reverse Cuthill-McKee ordering",
                EquationSolver::Sparse => "sparse supernodal LDL^T with approximate minimum degree ordering",
            }
        ),
    ];
    match &o.p_delta {
        Some(p) => lines.push(format!(
            "P-Delta: geometric stiffness from {} (iterated, at most {} iterations, tolerance {})",
            factors(model, &p.loads),
            p.max_iterations,
            num(p.tolerance)
        )),
        None => lines.push("P-Delta: not included (first-order analysis)".into()),
    }
    if let Some(r) = &session.results {
        let st = &r.stats;
        lines.push(format!(
            "Last analysis: {} equations, {} solver, {} warning(s){}",
            st.equations,
            st.solver,
            r.warnings.len(),
            st.pdelta_iterations.map(|n| format!(", P-Delta converged in {n} iterations")).unwrap_or_default()
        ));
    }
    lines.push(format!("Program: Keystone {}", env!("CARGO_PKG_VERSION")));
    s.push(section(heading("Analysis options and solver"), lines, None));

    // Design settings.
    let settings = &session.design.settings;
    let combos = |list: &Option<Vec<ResultSource>>| match list {
        None => "all combinations (or all static cases without combinations)".to_string(),
        Some(v) => v.iter().map(|&x| model.source_name(x).to_string()).collect::<Vec<_>>().join(", "),
    };
    let mut lines = vec![
        format!("Steel design combinations: {}", combos(&settings.steel_combos)),
        format!("Concrete design combinations: {}", combos(&settings.concrete_combos)),
    ];
    match &settings.service.deflection {
        Some(d) => lines.push(format!("Deflection limits: L/{} (live), L/{} (total), cantilevers × {}", num(d.live_divisor), num(d.total_divisor), num(d.cantilever_factor))),
        None => lines.push("Deflection limits: not set (defaults are used when the check runs)".into()),
    }
    match &settings.service.drift {
        Some(d) if d.seismic => lines.push(format!("Storey drift: seismic, Cd = {}, Ie = {}, allowable {}", num(d.cd), num(d.ie), percent(d.allowable))),
        Some(d) => lines.push(format!("Storey drift: wind, H/{}", num(d.wind_divisor))),
        None => lines.push("Storey drift: not set".into()),
    }
    s.push(section(heading("Design settings"), lines, None));

    // Assumptions.
    let mut lines = vec![
        "Members are modelled at their centre lines; joints are rigid unless end releases or offsets say otherwise.".to_string(),
        "Self weight is the material unit weight × the section area (× the weight modifier) over the member length, and unit weight × thickness for shells.".into(),
        "Supports are rigid in their restrained directions; springs are linear.".into(),
        "Reactions and member forces of combinations are linear superpositions of the load cases (no load-path changes).".into(),
    ];
    if !model.load_areas.is_empty() {
        lines.push("Floor load areas have no stiffness: their loads are distributed to the beams on their edges by the stated method.".into());
    }
    if !model.diaphragms.is_empty() {
        lines.push("Floors with a diaphragm are rigid in their plane.".into());
    }
    if !model.constraints.is_empty() {
        lines.push("Joint constraints are rigid in the degrees of freedom they constrain; a restrained DOF of a constrained joint keeps its restraint and leaves the constraint.".into());
    }
    if model.frames.values().any(|f| f.line_spring.is_some()) || model.areas.values().any(|a| a.springs.is_some()) {
        lines.push("Line and area springs are linear (Winkler) foundations acting in tension and compression; compression-only soil is not modelled.".into());
    }
    if !model.areas.is_empty() {
        lines.push("Shells are flat four-node (or three-node) elements; warped areas use their mean plane.".into());
    }
    lines.push("The engineer of record confirms these criteria, the loads and the geotechnical assumptions (not part of the model).".into());
    s.push(section(heading("Assumptions"), lines, None));

    DesignBasis { title: model.title.clone(), sections: s }
}
