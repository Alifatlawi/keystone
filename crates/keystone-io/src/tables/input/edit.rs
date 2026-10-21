//! Edited cells back to objects, and checking an object as a whole.

use super::*;

/// "Not applicable" cells accept only an empty text.
fn not_used(text: &str, what: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        Ok(())
    } else {
        Err(format!("not used by {what}"))
    }
}

/// A number in display units ("6", "300 mm") or a formula with the model's
/// named parameters ("span/2 + 0.3"), evaluated in display units. Returns SI.
fn number_or_formula(
    ctx: &Ctx,
    text: &str,
    q: Quantity,
    unit: Option<&str>,
) -> Result<f64, String> {
    let e = match parse_number(text, q, &ctx.units, unit) {
        Ok(v) => return Ok(v),
        Err(e) => e,
    };
    let t = text.trim();
    let formula = t.chars().skip(1).any(|c| "+-*/^()".contains(c)) || t.starts_with('(');
    match keystone_core::expr::eval(t, &ctx.model.parameters) {
        Ok(v) => Ok(ctx.units.from_display(q, v)),
        Err(fe) if formula => Err(fe),
        Err(_) => Err(e),
    }
}

fn rel(text: &str, ctx: &Ctx, unit: Option<&str>) -> Result<f64, String> {
    let v = number_or_formula(ctx, text, Q::Dimensionless, unit)?;
    if (0.0..=1.0).contains(&v) {
        Ok(v)
    } else {
        Err("relative distances run from 0 to 1".into())
    }
}

/// Parses "factor name; factor name; ..." into combination items.
fn parse_combo_items(
    m: &Model,
    this: Option<ComboId>,
    text: &str,
) -> Result<Vec<ComboItem>, String> {
    let mut items = Vec::new();
    for part in text.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        // "1.2*DEAD", "1.2×DEAD", "1.2 DEAD" or just "DEAD".
        let number = |a: &str| a.trim().parse::<f64>().ok();
        let (factor, name) = match part.split_once(['*', '×']) {
            Some((a, b)) if number(a).is_some() => (number(a).unwrap(), b.trim()),
            _ => match part.split_once(char::is_whitespace) {
                Some((a, b)) if number(a).is_some() => (number(a).unwrap(), b.trim()),
                _ => (1.0, part),
            },
        };
        if !factor.is_finite() {
            return Err(format!("'{part}': the factor must be a finite number"));
        }
        let source = if let Some(c) = m.cases.find(name).filter(|&c| m.cases[c].is_combinable()) {
            ResultSource::Case(c)
        } else if let Some(c) = m.combos.find(name) {
            if Some(c) == this || this.is_some_and(|t| combo_reaches(m, c, t)) {
                return Err(format!(
                    "'{name}' would make the combination include itself"
                ));
            }
            ResultSource::Combo(c)
        } else if m.cases.find(name).is_some() {
            return Err(format!("'{name}' is a modal case and cannot be combined"));
        } else {
            return Err(format!("there is no load case or combination '{name}'"));
        };
        items.push(ComboItem { source, factor });
    }
    Ok(items)
}

/// True when combination `from` includes `target`, directly or through others.
fn combo_reaches(m: &Model, from: ComboId, target: ComboId) -> bool {
    let mut stack = vec![from];
    let mut seen = BTreeSet::new();
    while let Some(c) = stack.pop() {
        if c == target {
            return true;
        }
        if !seen.insert(c) {
            continue;
        }
        if let Some(combo) = m.combos.get(c) {
            stack.extend(combo.items.iter().filter_map(|it| match it.source {
                ResultSource::Combo(x) => Some(x),
                ResultSource::Case(_) => None,
            }));
        }
    }
    false
}

/// Sets cell `col` of `obj` from `text` (display units). `key` is the row
/// being edited (`None` for a new row). `unit` is a unit taken from a pasted
/// header, used for numbers that carry none.
pub fn set_cell(
    ctx: &Ctx,
    t: TableId,
    key: Option<RowKey>,
    obj: &mut Obj,
    col: usize,
    text: &str,
    unit: Option<&str>,
) -> Result<(), String> {
    let cols = columns(t);
    let Some(c) = cols.get(col) else {
        return Err("no such column".into());
    };
    let m = ctx.model;
    if let Some(owner) = key.and_then(|k| row_owner(m, k)) {
        return Err(owner.read_only_reason(m));
    }
    let number = |q: Quantity| number_or_formula(ctx, text, q, unit);
    let options = || choices(m, t, col);
    // A load cannot join a pattern a generator owns (it would be replaced).
    let load_pattern = |text: &str| -> Result<PatternId, String> {
        let p = pick(&m.patterns, text)?;
        match m.pattern_owner(p) {
            Some(o) => Err(format!("pattern {} is {}", m.patterns.name_of(p), o.read_only_reason(m))),
            None => Ok(p),
        }
    };
    match c.kind {
        ColKind::Fixed => return Err(format!("{} is computed and cannot be edited", c.title)),
        ColKind::Name => {
            let name = check_name(text)?;
            if ctx.find(t, &name).is_some_and(|o| Some(o) != key) {
                return Err(format!("the name '{name}' is already used"));
            }
            set_name(obj, name);
            return Ok(());
        }
        _ => {}
    }
    match obj {
        Obj::AreaEdge(..) => return Err("line supports and hinges are edited in Assign › Area › Area edges…".into()),
        Obj::Joint(j) => match col {
            1..=3 => j.position[col - 1] = number(Q::Length)?,
            4..=9 => j.restraint[col - 4] = parse_bool(text)?,
            10 => {
                let t = text.trim();
                j.diaphragm = if t.is_empty() || t.eq_ignore_ascii_case("none") {
                    None
                } else {
                    Some(pick(&m.diaphragms, t)?)
                };
            }
            11 => {
                // Constraint names separated by commas or semicolons; empty: none.
                let mut list = Vec::new();
                for name in text.split([',', ';']).map(str::trim).filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none")) {
                    let id = pick(&m.constraints, name)?;
                    if !list.contains(&id) {
                        list.push(id);
                    }
                }
                j.constraints = list;
            }
            _ => {}
        },
        Obj::Frame(fr) => match col {
            1 => fr.joint_i = ctx.joint_or_err(text)?,
            2 => fr.joint_j = ctx.joint_or_err(text)?,
            3 => fr.section = pick(&m.sections, text)?,
            4 => fr.angle = number(Q::Angle)?,
            6 => fr.offsets.i = number(Q::Length)?,
            7 => fr.offsets.j = number(Q::Length)?,
            8 => fr.offsets.rigid_factor = number(Q::Dimensionless)?,
            10 => fr.insertion.cardinal = super::columns::parse_cardinal(text)?,
            11 => fr.insertion.local = parse_choice(text, &options())? == 1,
            12..=14 => fr.insertion.offset_i[col - 12] = number(Q::Length)?,
            15..=17 => fr.insertion.offset_j[col - 15] = number(Q::Length)?,
            18 => fr.insertion.transform_stiffness = parse_bool(text)?,
            _ => {}
        },
        Obj::Area(a) => match col {
            1 => {
                let names: Vec<&str> = text
                    .split(|ch: char| ch == ',' || ch == ';' || ch.is_whitespace())
                    .filter(|s| !s.is_empty())
                    .collect();
                let joints: Vec<JointId> = names
                    .iter()
                    .map(|n| ctx.joint_or_err(n))
                    .collect::<Result<_, _>>()?;
                // Curved edges belong to the old corners.
                if joints.len() != a.joints.len() {
                    a.curves.clear();
                }
                a.joints = joints;
            }
            2 => a.section = pick(&m.shell_sections, text)?,
            _ => {}
        },
        Obj::Opening(o) => {
            if col == 1 {
                o.joints = text
                    .split(|ch: char| ch == ',' || ch == ';' || ch.is_whitespace())
                    .filter(|s| !s.is_empty())
                    .map(|n| ctx.joint_or_err(n))
                    .collect::<Result<_, _>>()?;
            }
        }
        Obj::Material(x) => match col {
            1 => x.kind = MaterialKind::ALL[parse_choice(text, &options())?],
            2 => x.e = number(Q::Stress)?,
            3 => x.nu = number(Q::Dimensionless)?,
            4 => x.alpha = number(Q::ThermalCoefficient)?,
            5 => x.unit_weight = number(Q::UnitWeight)?,
            6 => x.unit_mass = number(Q::MassDensity)?,
            7 => x.fy = number(Q::Stress)?,
            8 => x.fu = number(Q::Stress)?,
            9 => x.fc = number(Q::Stress)?,
            _ => {}
        },
        Obj::Section(s) => match col {
            1 => s.material = pick(&m.materials, text)?,
            2 => s.shape = reshape(&s.shape, SHAPES[parse_choice(text, &options())?]),
            3..=7 => {
                if text.trim().is_empty() && dims(&s.shape)[col - 3].is_none() {
                    return Ok(());
                }
                if matches!(s.shape, SectionShape::General(_)) {
                    return Err("a general section has no dimensions (edit its properties in Define > Frame sections)".into());
                }
                if matches!(s.shape, SectionShape::Designed(_)) {
                    return Err("a Section Designer section has no dimensions here (edit it in Define > Section Designer)".into());
                }
                let v = number(Q::Length)?;
                set_dim(&mut s.shape, col - 3, v).map_err(|_| {
                    format!("a {} section has no {}", s.shape.kind_label(), c.title)
                })?;
            }
            _ => {}
        },
        Obj::Shell(s) => match col {
            1 => s.material = pick(&m.materials, text)?,
            2 => s.kind = ShellKind::ALL[parse_choice(text, &options())?],
            3 => s.thickness = number(Q::Length)?,
            4 => s.membrane_modifier = number(Q::Dimensionless)?,
            5 => s.bending_modifier = number(Q::Dimensionless)?,
            _ => {}
        },
        Obj::Pattern(p) => match col {
            1 => p.kind = PatternType::ALL[parse_choice(text, &options())?],
            2 => p.self_weight = number(Q::Dimensionless)?,
            _ => {}
        },
        Obj::JointLoad(l) => match col {
            0 => l.pattern = load_pattern(text)?,
            1 => l.joint = ctx.joint_or_err(text)?,
            2..=7 => l.values[col - 2] = number(if col < 5 { Q::Force } else { Q::Moment })?,
            // The cell may carry "; generated: …" after the axes.
            8 => {
                let opts = options();
                let k = parse_choice(text.split(';').next().unwrap_or(text), &opts)?;
                l.local = k == 1;
                l.system = (k >= 2).then(|| opts[k].clone());
            }
            _ => {}
        },
        Obj::FrameLoad(l) => match col {
            0 => l.pattern = load_pattern(text)?,
            1 => {
                l.frame = ctx
                    .frame(text)
                    .ok_or_else(|| format!("there is no frame '{}'", text.trim()))?
            }
            2 => {
                let to = FRAME_LOAD_TYPES[parse_choice(text, &options())?];
                if to != frame_load_type(&l.kind) {
                    let dir = match l.kind {
                        FrameLoadKind::Distributed { direction, .. }
                        | FrameLoadKind::Point { direction, .. }
                        | FrameLoadKind::PointMoment { direction, .. } => direction,
                        FrameLoadKind::Temperature { .. } | FrameLoadKind::TemperatureGradient { .. } | FrameLoadKind::Strain { .. } => LoadDirection::Gravity,
                    };
                    // New kinds start relative (fractions of the length).
                    l.absolute = false;
                    l.kind = match to {
                        "Distributed" => FrameLoadKind::uniform(dir, 0.0),
                        "Point" => FrameLoadKind::Point {
                            direction: dir,
                            at: 0.5,
                            value: 0.0,
                        },
                        "Point moment" => FrameLoadKind::PointMoment {
                            direction: if dir == LoadDirection::Gravity { LoadDirection::Local3 } else { dir },
                            at: 0.5,
                            value: 0.0,
                        },
                        "Temperature gradient" => FrameLoadKind::TemperatureGradient { direction: LoadDirection::Local2, delta: 0.0 },
                        "Axial strain" => FrameLoadKind::Strain { strain: FrameStrain::Axial, value: 0.0 },
                        "Axial displacement" => FrameLoadKind::Strain { strain: FrameStrain::Elongation, value: 0.0 },
                        "Curvature strain" => FrameLoadKind::Strain { strain: FrameStrain::Curvature3, value: 0.0 },
                        _ => FrameLoadKind::Temperature { delta: 0.0 },
                    };
                }
            }
            3 => {
                let to = LoadDirection::ALL[parse_choice(text, &options())?];
                match &mut l.kind {
                    FrameLoadKind::Distributed { direction, .. } | FrameLoadKind::Point { direction, .. } => *direction = to,
                    FrameLoadKind::PointMoment { direction, .. } => {
                        if to == LoadDirection::Gravity {
                            return Err("a moment turns about an axis: give a local or global axis".into());
                        }
                        *direction = to;
                    }
                    FrameLoadKind::TemperatureGradient { direction, .. } => {
                        if !matches!(to, LoadDirection::Local2 | LoadDirection::Local3) {
                            return Err("a temperature gradient runs across local 2 or local 3".into());
                        }
                        *direction = to;
                    }
                    FrameLoadKind::Temperature { .. } => not_used(text, "a temperature load")?,
                    FrameLoadKind::Strain { strain: strain @ (FrameStrain::Curvature2 | FrameStrain::Curvature3), .. } => {
                        *strain = match to {
                            LoadDirection::Local2 => FrameStrain::Curvature2,
                            LoadDirection::Local3 => FrameStrain::Curvature3,
                            _ => return Err("a curvature turns about local 2 or local 3".into()),
                        };
                    }
                    FrameLoadKind::Strain { .. } => not_used(text, "an axial strain or displacement")?,
                }
            }
            4..=7 => {
                let q = if l.joint_pattern.is_some() && l.kind.takes_joint_pattern() { Q::Dimensionless } else { frame_load_quantity(&l.kind) };
                // The table shows relative distances: edit them relative and
                // keep the load's own way of storing them.
                let absolute = l.absolute;
                let length = if m.frames.contains(l.frame) { m.frame_length(l.frame) } else { 1.0 };
                l.make_relative(length);
                match (&mut l.kind, col) {
                    (FrameLoadKind::Distributed { start, .. }, 4) => *start = rel(text, ctx, unit)?,
                    (FrameLoadKind::Distributed { end, .. }, 5) => *end = rel(text, ctx, unit)?,
                    (FrameLoadKind::Distributed { value_start, .. }, 6) => {
                        *value_start = number(q)?
                    }
                    (FrameLoadKind::Distributed { value_end, .. }, 7) => *value_end = number(q)?,
                    (FrameLoadKind::Point { at, .. } | FrameLoadKind::PointMoment { at, .. }, 4) => *at = rel(text, ctx, unit)?,
                    (FrameLoadKind::Point { value, .. } | FrameLoadKind::PointMoment { value, .. }, 6) => *value = number(q)?,
                    (FrameLoadKind::Temperature { delta } | FrameLoadKind::TemperatureGradient { delta, .. }, 6) => *delta = number(q)?,
                    (FrameLoadKind::Strain { value, .. }, 6) => *value = number(q)?,
                    (k, _) => not_used(
                        text,
                        match k {
                            FrameLoadKind::Point { .. } => "a point load",
                            FrameLoadKind::PointMoment { .. } => "a point moment",
                            FrameLoadKind::Strain { .. } => "a strain load",
                            _ => "a temperature load",
                        },
                    )?,
                }
                if absolute {
                    l.make_absolute(length);
                }
            }
            _ => {}
        },
        Obj::AreaLoad(l) => match col {
            0 => l.pattern = load_pattern(text)?,
            1 => {
                l.area = ctx
                    .area(text)
                    .ok_or_else(|| format!("there is no area '{}'", text.trim()))?
            }
            2 => {
                let to = parse_choice(text, &options())?;
                let dir = l.kind.direction().unwrap_or(LoadDirection::Gravity);
                // Corners of the area: a new linear load starts from its first
                // three, a hydrostatic one with the level at its top.
                let corners: Vec<[f64; 3]> = m
                    .areas
                    .get(l.area)
                    .map(|a| a.joints.iter().filter_map(|&j| m.joints.get(j).map(|j| j.position)).collect())
                    .unwrap_or_default();
                l.kind = match (to, &l.kind) {
                    (0, k) if !matches!(k, AreaLoadKind::Uniform { .. }) => AreaLoadKind::Uniform { direction: dir, value: 0.0 },
                    (1, k) if !matches!(k, AreaLoadKind::Temperature { .. }) => AreaLoadKind::Temperature { delta: 0.0 },
                    (2, k) if !matches!(k, AreaLoadKind::Linear { .. }) => {
                        if corners.len() < 3 {
                            return Err("the area needs three corners".into());
                        }
                        AreaLoadKind::Linear { direction: dir, points: [corners[0], corners[1], corners[2]], values: [0.0; 3] }
                    }
                    (3, k) if !matches!(k, AreaLoadKind::Hydrostatic { .. }) => AreaLoadKind::Hydrostatic {
                        direction: LoadDirection::Local3,
                        level: corners.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max).max(0.0),
                        unit_weight: 0.0,
                    },
                    (4, k) if !matches!(k, AreaLoadKind::TemperatureGradient { .. }) => AreaLoadKind::TemperatureGradient { delta: 0.0 },
                    (5..=10, k) if area_load_type_index(k) != to => AreaLoadKind::Strain { strain: ShellStrain::ALL[to - 5], value: 0.0 },
                    (11, k) if !matches!(k, AreaLoadKind::ZProfile { .. }) => {
                        return Err("a profile in Z is written by Define › Earth and water pressure…".into());
                    }
                    (_, k) => k.clone(),
                };
            }
            3 => {
                let to = LoadDirection::ALL[parse_choice(text, &options())?];
                match &mut l.kind {
                    AreaLoadKind::Uniform { direction, .. }
                    | AreaLoadKind::Linear { direction, .. }
                    | AreaLoadKind::Hydrostatic { direction, .. }
                    | AreaLoadKind::ZProfile { direction, .. } => *direction = to,
                    AreaLoadKind::Temperature { .. } | AreaLoadKind::TemperatureGradient { .. } => not_used(text, "a temperature load")?,
                    AreaLoadKind::Strain { .. } => not_used(text, "a strain load")?,
                }
            }
            4 => {
                let q = if l.joint_pattern.is_some() && l.kind.takes_joint_pattern() { Q::Dimensionless } else { area_load_quantity(&l.kind) };
                match &mut l.kind {
                    AreaLoadKind::Uniform { value, .. } => *value = number(q)?,
                    AreaLoadKind::Temperature { delta } | AreaLoadKind::TemperatureGradient { delta } => *delta = number(q)?,
                    AreaLoadKind::Strain { value, .. } => *value = number(q)?,
                    AreaLoadKind::Hydrostatic { unit_weight, .. } => *unit_weight = number(q)?,
                    AreaLoadKind::Linear { .. } => {
                        return Err("a linear load has three values: edit it in Assign › Area loads…".into());
                    }
                    AreaLoadKind::ZProfile { .. } => {
                        return Err("a profile in Z has a value at each height: it is written by Define › Earth and water pressure…".into());
                    }
                }
            }
            _ => {}
        },
        Obj::FreeLoad(l) => match col {
            0 => l.pattern = pick(&m.patterns, text)?,
            4 => l.values[0] = number(free_load_quantity(l))?,
            5 => {
                let second = matches!(l.shape, FreeShape::Line { .. }) || (l.shape.is_surface() && !l.variation.is_uniform());
                if second {
                    l.values[1] = number(free_load_quantity(l))?;
                } else {
                    not_used(text, "a uniform or concentrated free load")?;
                }
            }
            6 => {
                let to = LoadDirection::ALL[parse_choice(text, &options())?];
                let allowed: &[LoadDirection] = if l.is_moment() { &FREE_MOMENT_AXES } else { &FREE_DIRECTIONS };
                if !allowed.contains(&to) {
                    return Err(if l.is_moment() {
                        "a free moment turns about global X, Y, Z or the surface normal (local 3)".into()
                    } else {
                        "a free load acts in a global direction or normal to the surface (local 3)".into()
                    });
                }
                l.direction = to;
            }
            7 => {
                if matches!(l.shape, FreeShape::Rectangle { .. }) {
                    l.rotation = number(Q::Angle)?;
                } else {
                    not_used(text, "a load that is not rectangular")?;
                }
            }
            10 => l.comment = text.trim().to_string(),
            _ => {}
        },
        Obj::MemberSet(set) => {
            if col == 1 {
                set.frames = parse_set_frames(ctx, text)?;
            }
        }
        Obj::Group(g) => {
            let o = &mut g.objects;
            match col {
                1 => g.color = parse_colour(text)?,
                2 => o.joints = parse_names(text, "joint", |n| ctx.joint(n))?,
                3 => o.frames = parse_names(text, "frame", |n| ctx.frame(n))?,
                4 => o.areas = parse_names(text, "area", |n| ctx.area(n))?,
                5 => o.load_areas = parse_names(text, "floor load area", |n| m.load_areas.find(n))?,
                6 => o.member_sets = parse_names(text, "member set", |n| m.member_sets.find(n))?,
                7 => o.openings = parse_names(text, "opening", |n| m.openings.find(n))?,
                _ => {}
            }
        }
        Obj::LoadArea(a) => match col {
            1 => {
                a.joints = text
                    .split(|ch: char| ch == ',' || ch == ';' || ch.is_whitespace())
                    .filter(|s| !s.is_empty())
                    .map(|n| ctx.joint_or_err(n))
                    .collect::<Result<_, _>>()?;
            }
            2 => {
                a.distribution = match parse_choice(text, &options())? {
                    0 => Distribution::TwoWay,
                    1 => match a.distribution {
                        d @ Distribution::OneWay { .. } => d,
                        _ => Distribution::OneWay { angle: 0.0 },
                    },
                    _ => Distribution::Tributary,
                };
            }
            3 => match &mut a.distribution {
                Distribution::OneWay { angle } => *angle = number(Q::Angle)?,
                _ => not_used(text, "two-way and tributary distribution (choose one-way for a span direction)")?,
            },
            4 => a.loads = parse_load_area_loads(ctx, text, unit, &a.loads)?,
            _ => {}
        },
        Obj::Case(_) => {}
        Obj::Combo(cb) => match col {
            1 => cb.kind = ComboType::ALL[parse_choice(text, &options())?],
            2 => {
                let this = match key {
                    Some(RowKey::Combo(id)) => Some(id),
                    _ => None,
                };
                cb.items = parse_combo_items(m, this, text)?;
            }
            _ => {}
        },
        Obj::Storey(s) => match col {
            1 => s.elevation = number(Q::Length)?,
            2 => s.height = number(Q::Length)?,
            3 => {
                let t = text.trim();
                s.diaphragm = if t.is_empty() || t.eq_ignore_ascii_case("none") { None } else { Some(pick(&m.diaphragms, t)?) };
            }
            _ => {}
        },
        Obj::SectionCut(c) => set_cut_cell(c, col, text, &options, &number, m)?,
        Obj::Seismic(_) | Obj::Wind(_) => {
            return Err("generated loads are changed in their windows (Define › Seismic loads… or Wind loads…)".into());
        }
    }
    Ok(())
}

/// The loads cell of a floor load area: "PATTERN pressure [direction]
/// [projected]" items separated by semicolons ("DEAD 2; LIVE 3; S 0.8
/// projected"), pressures in display units or with a unit. An item written
/// exactly as shown keeps its load unchanged (so the rounding of the display
/// never changes the other loads, and linear loads and loads of generated
/// patterns pass through); new linear loads are entered in Define › Floor
/// load areas…, and generated patterns cannot get new loads.
fn parse_load_area_loads(ctx: &Ctx, text: &str, unit: Option<&str>, old: &[LoadAreaLoad]) -> Result<Vec<LoadAreaLoad>, String> {
    let m = ctx.model;
    let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = Vec::new();
    for item in text.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(l) = old.iter().find(|l| norm(&load_area_load_text(l, m, &ctx.units)) == norm(item)) {
            out.push(l.clone());
            continue;
        }
        let (name, rest) = item.split_once(char::is_whitespace).ok_or_else(|| format!("'{item}': write a pattern and a pressure, e.g. LIVE 3"))?;
        let pattern = m.patterns.find(name.trim()).ok_or_else(|| format!("there is no load pattern '{}'", name.trim()))?;
        if let Some(o) = m.pattern_owner(pattern) {
            return Err(format!("pattern {} is {}", name.trim(), o.read_only_reason(m)));
        }
        let mut rest = rest.trim().to_string();
        if rest.to_lowercase().contains("linear") {
            return Err("enter or change linear loads in Define › Floor load areas…".into());
        }
        let mut projected = false;
        if rest.to_lowercase().ends_with("projected") {
            projected = true;
            rest.truncate(rest.len() - "projected".len());
            rest = rest.trim().to_string();
        }
        let mut direction = LoadDirection::Gravity;
        for d in LOAD_AREA_DIRECTIONS {
            let label = d.label().to_lowercase();
            if rest.to_lowercase().ends_with(&label) {
                direction = d;
                rest.truncate(rest.len() - label.len());
                rest = rest.trim().to_string();
                break;
            }
        }
        let value = number_or_formula(ctx, &rest, Q::Pressure, unit).map_err(|e| format!("'{item}': {e}"))?;
        out.push(LoadAreaLoad { projected: projected && direction != LoadDirection::Local3, ..LoadAreaLoad::uniform(pattern, value, direction) });
    }
    // Loads of generated patterns stay with their generator.
    for l in old.iter().filter(|l| m.pattern_owner(l.pattern).is_some()) {
        if !out.contains(l) {
            return Err(format!("the load of pattern {} is {}", m.patterns.name_of(l.pattern), m.pattern_owner(l.pattern).unwrap().read_only_reason(m)));
        }
    }
    Ok(out)
}

/// Object names separated by commas, semicolons or blanks ("3, 4, 5" or
/// "3 4 5"), each of which must exist.
fn parse_names<I: Ord>(text: &str, what: &str, find: impl Fn(&str) -> Option<I>) -> Result<BTreeSet<I>, String> {
    text.split([',', ';', ' ', '\t'])
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| find(n).ok_or_else(|| format!("there is no {what} '{n}'")))
        .collect()
}

/// A colour as "#RRGGBB" (or "RRGGBB") or "R, G, B" with 0 to 255 each.
pub fn parse_colour(text: &str) -> Result<[u8; 3], String> {
    let t = text.trim();
    let err = || format!("'{t}' is not a colour: write #RRGGBB (e.g. #E69F00) or R, G, B (e.g. 230, 159, 0)");
    let hex = t.strip_prefix('#').unwrap_or(t);
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        let byte = |k: usize| u8::from_str_radix(&hex[k..k + 2], 16).map_err(|_| err());
        return Ok([byte(0)?, byte(2)?, byte(4)?]);
    }
    let parts: Vec<&str> = t.split([',', ';', ' ']).map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.len() == 3 {
        let mut c = [0u8; 3];
        for (k, p) in parts.iter().enumerate() {
            c[k] = p.parse::<u8>().map_err(|_| err())?;
        }
        return Ok(c);
    }
    Err(err())
}

/// Frame names of a member set ("3, 4, 5" or "3 4 5"), put in order along
/// the member when they form one chain in another order.
fn parse_set_frames(ctx: &Ctx, text: &str) -> Result<Vec<FrameId>, String> {
    let mut frames = Vec::new();
    for name in text.split([',', ';', ' ', '\t']).filter(|n| !n.trim().is_empty()) {
        frames.push(ctx.frame(name).ok_or_else(|| format!("there is no frame '{}'", name.trim()))?);
    }
    let m = ctx.model;
    if keystone_core::groups::member_set::layout(m, &frames).is_err() {
        let set: BTreeSet<FrameId> = frames.iter().copied().collect();
        if set.len() == frames.len() {
            if let Ok(chain) = keystone_core::groups::member_set::order_chain(m, &set) {
                return Ok(chain);
            }
        }
    }
    Ok(frames)
}

/// One cell of a section cut: the type, the group (group cuts), the side, the
/// point and normal (plane cuts).
fn set_cut_cell(
    c: &mut SectionCut,
    col: usize,
    text: &str,
    options: &dyn Fn() -> Vec<String>,
    number: &dyn Fn(Quantity) -> Result<f64, String>,
    m: &Model,
) -> Result<(), String> {
    match col {
        1 => {
            let plane = parse_choice(text, &options())? == 1;
            c.definition = match (&c.definition, plane) {
                (CutDefinition::Plane { .. }, false) => CutDefinition::Group {
                    group: m.groups.first_id().ok_or("define a group first (Define › Groups…)")?,
                    reverse: false,
                },
                (CutDefinition::Group { .. }, true) => {
                    CutDefinition::Plane { point: [0.0; 3], normal: [0.0, 0.0, 1.0], negative: false, limit: None }
                }
                (d, _) => d.clone(),
            };
        }
        2 => match &mut c.definition {
            CutDefinition::Group { group, .. } => *group = pick(&m.groups, text)?,
            CutDefinition::Plane { .. } => not_used(text, "a plane cut")?,
        },
        3 => {
            let v = parse_bool(text)?;
            match &mut c.definition {
                CutDefinition::Group { reverse, .. } => *reverse = v,
                CutDefinition::Plane { negative, .. } => *negative = v,
            }
        }
        4..=9 => match &mut c.definition {
            CutDefinition::Plane { point, normal, .. } => {
                if col < 7 {
                    point[col - 4] = number(Q::Length)?;
                } else {
                    normal[col - 7] = number(Q::Dimensionless)?;
                }
            }
            CutDefinition::Group { .. } => not_used(text, "a group cut")?,
        },
        _ => {}
    }
    Ok(())
}

/// Checks an edited or new object as a whole.
pub fn validate(ctx: &Ctx, obj: &Obj) -> Result<(), String> {
    let m = ctx.model;
    match obj {
        Obj::FreeLoad(l) => {
            if let Some(p) = l.problem() {
                return Err(p);
            }
        }
        Obj::Storey(s) => {
            if !(s.height > 0.0) {
                return Err("the storey height must be positive".into());
            }
            if !s.elevation.is_finite() {
                return Err("the elevation must be a number".into());
            }
        }
        Obj::SectionCut(c) => {
            if let CutDefinition::Plane { normal, .. } = &c.definition {
                if normal.iter().all(|&v| v == 0.0) {
                    return Err("the cut plane needs a normal direction".into());
                }
            }
            if let CutDefinition::Group { group, .. } = &c.definition {
                if !m.groups.contains(*group) {
                    return Err("the group of the cut no longer exists".into());
                }
            }
        }
        Obj::MemberSet(set) => {
            keystone_core::groups::member_set::layout(m, &set.frames)?;
        }
        Obj::Frame(f) => {
            if f.joint_i == f.joint_j {
                return Err("joint I and joint J must be different joints".into());
            }
            if !m.joints.contains(f.joint_i) || !m.joints.contains(f.joint_j) {
                return Err("both end joints must exist".into());
            }
            if !m.sections.contains(f.section) {
                return Err("choose a frame section".into());
            }
            let len = distance(m.joints[f.joint_i].position, m.joints[f.joint_j].position);
            if f.offsets.i < 0.0 || f.offsets.j < 0.0 {
                return Err("end offsets must not be negative".into());
            }
            if !(0.0..=1.0).contains(&f.offsets.rigid_factor) {
                return Err("the rigid factor runs from 0 to 1".into());
            }
            if (f.offsets.i + f.offsets.j) * f.offsets.rigid_factor >= len * 0.999 {
                return Err("the end offsets exceed the member length".into());
            }
        }
        Obj::Area(a) => {
            if !(3..=4).contains(&a.joints.len()) {
                return Err("an area needs 3 or 4 joints".into());
            }
            let distinct: BTreeSet<JointId> = a.joints.iter().copied().collect();
            if distinct.len() != a.joints.len() {
                return Err("the joints of an area must be different".into());
            }
            let pts: Vec<[f64; 3]> = a.joints.iter().map(|&j| m.joints[j].position).collect();
            let tol = m.merge_tolerance();
            if polygon_area(&pts) <= tol * tol {
                return Err("the joints do not enclose an area".into());
            }
            if !m.shell_sections.contains(a.section) {
                return Err("choose a shell section".into());
            }
        }
        Obj::Opening(o) => {
            let distinct: BTreeSet<JointId> = o.joints.iter().copied().collect();
            if distinct.len() < 3 || distinct.len() != o.joints.len() {
                return Err("an opening needs at least three different corner joints".into());
            }
            let pts: Vec<[f64; 3]> = o.joints.iter().map(|&j| m.joints[j].position).collect();
            if let Some(p) = keystone_core::polygon::polygon_problem(m, &pts) {
                return Err(format!("the corners do not make an opening: {p}"));
            }
            // Openings may not overlap (the row's own opening, under its
            // current name or corners, is left out).
            let mut probe = m.clone();
            let mine: Vec<OpeningId> = probe
                .openings
                .iter()
                .filter(|(_, x)| x.name == o.name || x.joints.iter().copied().collect::<BTreeSet<_>>() == distinct)
                .map(|(id, _)| id)
                .collect();
            for id in mine {
                probe.openings.remove(id);
            }
            let id = probe.add_opening(o.joints.clone());
            if let Some(&other) = probe.opening_overlaps(id).first() {
                return Err(format!("it overlaps opening {} (join them into one opening)", probe.openings[other].name));
            }
        }
        Obj::Material(x) => x.validate()?,
        Obj::Section(s) => s.shape.validate()?,
        Obj::Shell(s) => {
            if !(s.thickness > 0.0) {
                return Err("the thickness must be positive".into());
            }
            if s.membrane_modifier < 0.0 || s.bending_modifier < 0.0 {
                return Err("stiffness factors must not be negative".into());
            }
            if let Some(r) = &s.ribs {
                r.validate(s.thickness)?;
            }
        }
        Obj::LoadArea(a) => {
            if let Some(p) = a.problems(m).into_iter().next() {
                return Err(p);
            }
            keystone_loads::area_to_frame::layout::Layout::new(m, a).map_err(|e| format!("the corners do not make a floor load area: {e}"))?;
            if let Distribution::OneWay { angle } = a.distribution {
                if !angle.is_finite() {
                    return Err("the span angle must be a number".into());
                }
            }
        }
        Obj::FrameLoad(l) => {
            if let FrameLoadKind::Distributed { start, end, .. } = l.kind {
                if start > end {
                    return Err("the start must not lie beyond the end".into());
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// Applies `f`, an edit of the rows of table `t`, with what must follow such
/// an edit in the same step: floor load areas are distributed to the beams
/// again, areas a changed opening cuts are meshed, and the places that name
/// storeys follow renamed storeys. The table editor, pasting and the table
/// import all edit through this.
pub fn edit_model(m: &mut Model, t: TableId, f: impl FnOnce(&mut Model)) {
    let storeys: Vec<(StoreyId, String)> = if t == TableId::Storeys { m.storeys.iter().map(|(id, s)| (id, s.name.clone())).collect() } else { Vec::new() };
    f(m);
    if t == TableId::LoadAreas {
        keystone_loads::area_to_frame::update(m);
    }
    if t == TableId::Openings {
        m.mesh_cut_areas();
    }
    // Grid storey ranges and Z labels follow a renamed storey.
    let renames: Vec<(String, String)> =
        storeys.into_iter().filter_map(|(id, old)| m.storeys.get(id).filter(|s| s.name != old).map(|s| (old, s.name.clone()))).collect();
    if !renames.is_empty() {
        m.follow_storey_renames(&renames);
    }
}
