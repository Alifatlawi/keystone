//! Objects to cells in display units, and the rows of each input table.

use super::*;

fn releases_summary(r: &Releases) -> String {
    let end = |e: &[bool; 6]| {
        e.iter()
            .zip(RELEASE_LABELS)
            .filter(|(on, _)| **on)
            .map(|(_, l)| l)
            .collect::<Vec<_>>()
            .join(" ")
    };
    match (r.i.iter().any(|&x| x), r.j.iter().any(|&x| x)) {
        (false, false) => String::new(),
        (true, false) => format!("I: {}", end(&r.i)),
        (false, true) => format!("J: {}", end(&r.j)),
        (true, true) => format!("I: {}; J: {}", end(&r.i), end(&r.j)),
    }
}

/// (depth, width, flange thickness, web thickness, outside corner radius)
/// where the shape has them.
pub(crate) fn dims(s: &SectionShape) -> [Option<f64>; 5] {
    match *s {
        SectionShape::Rectangle { depth, width } => [Some(depth), Some(width), None, None, None],
        SectionShape::Circle { diameter } => [Some(diameter), None, None, None, None],
        SectionShape::Pipe {
            diameter,
            thickness,
        } => [Some(diameter), None, None, Some(thickness), None],
        SectionShape::Tube {
            depth,
            width,
            flange_thickness,
            web_thickness,
            corner_radius,
        } => [
            Some(depth),
            Some(width),
            Some(flange_thickness),
            Some(web_thickness),
            Some(corner_radius),
        ],
        SectionShape::Angle {
            depth,
            width,
            flange_thickness,
            web_thickness,
            ..
        }
        | SectionShape::DoubleAngle {
            depth,
            width,
            flange_thickness,
            web_thickness,
            ..
        } => [
            Some(depth),
            Some(width),
            Some(flange_thickness),
            Some(web_thickness),
            None,
        ],
        SectionShape::ISection {
            depth,
            flange_width,
            flange_thickness,
            web_thickness,
            ..
        }
        | SectionShape::Channel {
            depth,
            flange_width,
            flange_thickness,
            web_thickness,
            ..
        }
        | SectionShape::Tee {
            depth,
            flange_width,
            flange_thickness,
            web_thickness,
            ..
        } => [
            Some(depth),
            Some(flange_width),
            Some(flange_thickness),
            Some(web_thickness),
            None,
        ],
        SectionShape::DoubleChannel {
            depth,
            flange_width,
            flange_thickness,
            web_thickness,
            ..
        } => [
            Some(depth),
            Some(flange_width),
            Some(flange_thickness),
            Some(web_thickness),
            None,
        ],
        SectionShape::AsymmetricI {
            depth,
            top_flange_width,
            top_flange_thickness,
            bottom_flange_width,
            web_thickness,
            ..
        } => [
            Some(depth),
            Some(top_flange_width.max(bottom_flange_width)),
            Some(top_flange_thickness),
            Some(web_thickness),
            None,
        ],
        SectionShape::General(_) | SectionShape::Designed(_) => [None; 5],
    }
}

pub(crate) fn set_dim(s: &mut SectionShape, k: usize, v: f64) -> Result<(), String> {
    let slot: Option<&mut f64> = match (s, k) {
        (SectionShape::Rectangle { depth, .. }, 0) => Some(depth),
        (SectionShape::Rectangle { width, .. }, 1) => Some(width),
        (SectionShape::Circle { diameter }, 0) | (SectionShape::Pipe { diameter, .. }, 0) => {
            Some(diameter)
        }
        (SectionShape::Pipe { thickness, .. }, 3) => Some(thickness),
        (
            SectionShape::Tube { depth, .. }
            | SectionShape::Angle { depth, .. }
            | SectionShape::DoubleAngle { depth, .. }
            | SectionShape::ISection { depth, .. }
            | SectionShape::Channel { depth, .. }
            | SectionShape::DoubleChannel { depth, .. }
            | SectionShape::AsymmetricI { depth, .. }
            | SectionShape::Tee { depth, .. },
            0,
        ) => Some(depth),
        (
            SectionShape::Tube { width, .. }
            | SectionShape::Angle { width, .. }
            | SectionShape::DoubleAngle { width, .. },
            1,
        ) => Some(width),
        (
            SectionShape::ISection { flange_width, .. }
            | SectionShape::Channel { flange_width, .. }
            | SectionShape::DoubleChannel { flange_width, .. }
            | SectionShape::Tee { flange_width, .. },
            1,
        ) => Some(flange_width),
        (
            SectionShape::Tube {
                flange_thickness, ..
            }
            | SectionShape::Angle {
                flange_thickness, ..
            }
            | SectionShape::DoubleAngle {
                flange_thickness, ..
            }
            | SectionShape::ISection {
                flange_thickness, ..
            }
            | SectionShape::Channel {
                flange_thickness, ..
            }
            | SectionShape::DoubleChannel {
                flange_thickness, ..
            }
            | SectionShape::Tee {
                flange_thickness, ..
            },
            2,
        ) => Some(flange_thickness),
        (
            SectionShape::Tube { web_thickness, .. }
            | SectionShape::Angle { web_thickness, .. }
            | SectionShape::DoubleAngle { web_thickness, .. }
            | SectionShape::ISection { web_thickness, .. }
            | SectionShape::Channel { web_thickness, .. }
            | SectionShape::DoubleChannel { web_thickness, .. }
            | SectionShape::AsymmetricI { web_thickness, .. }
            | SectionShape::Tee { web_thickness, .. },
            3,
        ) => Some(web_thickness),
        (SectionShape::Tube { corner_radius, .. }, 4) => Some(corner_radius),
        _ => None,
    };
    match slot {
        Some(x) => {
            *x = v;
            Ok(())
        }
        None => Err("this shape has no such dimension".into()),
    }
}

/// The shape `label` with dimensions taken over from `old` where possible.
pub(crate) fn reshape(old: &SectionShape, label: &str) -> SectionShape {
    if old.kind_label() == label {
        return old.clone();
    }
    let (d, b) = old.outline();
    let [_, _, tf, tw, _] = dims(old);
    let tf = tf.unwrap_or(d / 15.0);
    let tw = tw.unwrap_or(b / 20.0);
    match label {
        "Rectangle" => SectionShape::Rectangle { depth: d, width: b },
        "Circle" => SectionShape::Circle { diameter: d },
        "Pipe" => SectionShape::Pipe {
            diameter: d,
            thickness: tw.min(d / 4.0),
        },
        "Tube" => SectionShape::Tube {
            depth: d,
            width: b,
            flange_thickness: tf,
            web_thickness: tw,
            corner_radius: 0.0,
        },
        "Channel" => SectionShape::Channel {
            depth: d,
            flange_width: b,
            flange_thickness: tf,
            web_thickness: tw,
            root_radius: 0.0,
        },
        "Tee" => SectionShape::Tee {
            depth: d,
            flange_width: b,
            flange_thickness: tf,
            web_thickness: tw,
            root_radius: 0.0,
        },
        "Angle" => SectionShape::Angle {
            depth: d,
            width: b,
            flange_thickness: tf,
            web_thickness: tw,
            root_radius: 0.0,
        },
        "Double angle" => SectionShape::DoubleAngle {
            depth: d,
            width: b / 2.0,
            flange_thickness: tf,
            web_thickness: tw,
            separation: 0.01,
            root_radius: 0.0,
        },
        "General" => SectionShape::General(old.properties()),
        _ => SectionShape::ISection {
            depth: d,
            flange_width: b,
            flange_thickness: tf,
            web_thickness: tw,
            root_radius: 0.0,
        },
    }
}

pub(crate) fn frame_load_type(k: &FrameLoadKind) -> &'static str {
    match k {
        FrameLoadKind::Distributed { .. } => FRAME_LOAD_TYPES[0],
        FrameLoadKind::Point { .. } => FRAME_LOAD_TYPES[1],
        FrameLoadKind::Temperature { .. } => FRAME_LOAD_TYPES[2],
        FrameLoadKind::PointMoment { .. } => FRAME_LOAD_TYPES[3],
        FrameLoadKind::TemperatureGradient { .. } => FRAME_LOAD_TYPES[4],
        FrameLoadKind::Strain { strain: FrameStrain::Axial, .. } => FRAME_LOAD_TYPES[5],
        FrameLoadKind::Strain { strain: FrameStrain::Elongation, .. } => FRAME_LOAD_TYPES[6],
        FrameLoadKind::Strain { .. } => FRAME_LOAD_TYPES[7],
    }
}

pub(crate) fn frame_load_quantity(k: &FrameLoadKind) -> Quantity {
    match k {
        FrameLoadKind::Distributed { .. } => Q::ForcePerLength,
        FrameLoadKind::Point { .. } => Q::Force,
        FrameLoadKind::Temperature { .. } | FrameLoadKind::TemperatureGradient { .. } => Q::TemperatureChange,
        FrameLoadKind::PointMoment { .. } => Q::Moment,
        FrameLoadKind::Strain { strain, .. } => strain_quantity(*strain),
    }
}

/// The unit of an imposed strain's value: ε, Δ (length) or κ (1/length).
pub(crate) fn strain_quantity(s: FrameStrain) -> Quantity {
    match s {
        FrameStrain::Axial => Q::Dimensionless,
        FrameStrain::Elongation => Q::Displacement,
        FrameStrain::Curvature2 | FrameStrain::Curvature3 => Q::Curvature,
    }
}

pub(crate) fn area_load_quantity(k: &AreaLoadKind) -> Quantity {
    match k {
        AreaLoadKind::Uniform { .. } | AreaLoadKind::Linear { .. } | AreaLoadKind::ZProfile { .. } => Q::Pressure,
        AreaLoadKind::Temperature { .. } | AreaLoadKind::TemperatureGradient { .. } => Q::TemperatureChange,
        AreaLoadKind::Hydrostatic { .. } => Q::UnitWeight,
        AreaLoadKind::Strain { strain, .. } if strain.is_curvature() => Q::Curvature,
        AreaLoadKind::Strain { .. } => Q::Dimensionless,
    }
}

/// The unit of a free load's values: a force, moment, line load or pressure.
pub(crate) fn free_load_quantity(l: &FreeLoad) -> Quantity {
    match l.shape {
        FreeShape::Point { .. } if l.is_moment() => Q::Moment,
        FreeShape::Point { .. } => Q::Force,
        FreeShape::Line { .. } => Q::ForcePerLength,
        _ => Q::Pressure,
    }
}

/// The type cell of an area load (an index into `AREA_LOAD_TYPES`).
pub(crate) fn area_load_type_index(k: &AreaLoadKind) -> usize {
    match k {
        AreaLoadKind::Uniform { .. } => 0,
        AreaLoadKind::Temperature { .. } => 1,
        AreaLoadKind::Linear { .. } => 2,
        AreaLoadKind::Hydrostatic { .. } => 3,
        AreaLoadKind::TemperatureGradient { .. } => 4,
        AreaLoadKind::Strain { strain, .. } => 5 + strain.index(),
        AreaLoadKind::ZProfile { .. } => 11,
    }
}

/// The loads cell of a floor load area: "DEAD 2; LIVE 3 Local 3 projected"
/// (pressures in display units; the direction when not gravity; linear
/// loads as their three values, edited in Define › Floor load areas…).
pub fn load_area_loads_text(a: &LoadArea, m: &Model, u: &UnitSystem) -> String {
    a.loads.iter().map(|l| load_area_load_text(l, m, u)).collect::<Vec<_>>().join("; ")
}

/// One load of [`load_area_loads_text`].
pub fn load_area_load_text(l: &LoadAreaLoad, m: &Model, u: &UnitSystem) -> String {
    let mut s = format!("{} ", m.patterns.name_of(l.pattern));
    match &l.linear {
        None => s.push_str(&fmt_quantity(l.value, Q::Pressure, u)),
        Some(f) => s.push_str(&format!("linear {}", f.values.map(|v| fmt_quantity(v, Q::Pressure, u)).join("/"))),
    }
    if l.direction != LoadDirection::Gravity {
        s.push(' ');
        s.push_str(l.direction.label());
    }
    if l.projected && l.direction != LoadDirection::Local3 {
        s.push_str(" projected");
    }
    s
}

/// An options cell with the generator that owns the load (read-only rows).
pub(crate) fn with_owner(text: String, owner: Option<LoadOwner>, m: &Model) -> String {
    match owner {
        None => text,
        Some(o) if text.is_empty() => format!("generated: {}", o.label(m)),
        Some(o) => format!("{text}; generated: {}", o.label(m)),
    }
}

/// The "Options" cell of a frame load: absolute distances, projected length.
pub(crate) fn frame_load_options(l: &FrameLoad, m: &Model) -> String {
    let mut o = Vec::new();
    if l.absolute {
        o.push("absolute distances");
    }
    if l.uses_projection() {
        o.push("per projected length");
    }
    let mut o: Vec<String> = o.into_iter().map(String::from).collect();
    if let Some(p) = l.joint_pattern.filter(|_| l.kind.takes_joint_pattern()) {
        o.push(format!("× joint pattern '{}'", m.joint_patterns.name_of(p)));
    }
    if let Some(s) = &l.system {
        o.push(format!("X, Y, Z of '{s}'"));
    }
    o.join(", ")
}

/// The "Options" cell of an area load: the hydrostatic level, projected area.
pub(crate) fn area_load_options(l: &AreaLoad, u: &UnitSystem, m: &Model) -> String {
    let mut o = Vec::new();
    if let AreaLoadKind::Hydrostatic { level, .. } = l.kind {
        o.push(format!("level Z = {}", fmt_quantity(level, Q::Length, u)));
    }
    if let AreaLoadKind::ZProfile { points, .. } = &l.kind {
        o.push(format!("at Z = {}", points.iter().map(|p| fmt_quantity(p[0], Q::Length, u)).collect::<Vec<_>>().join(" / ")));
    }
    if l.projected && l.kind.direction().is_some_and(|d| d.is_global()) {
        o.push("per projected area".into());
    }
    if let Some(p) = l.joint_pattern.filter(|_| l.kind.takes_joint_pattern()) {
        o.push(format!("× joint pattern '{}'", m.joint_patterns.name_of(p)));
    }
    if let Some(s) = &l.system {
        o.push(format!("X, Y, Z of '{s}'"));
    }
    o.join(", ")
}

fn pattern_factors(m: &Model, loads: &[PatternFactor]) -> String {
    if loads.is_empty() {
        return "no loads".into();
    }
    loads
        .iter()
        .map(|pf| {
            format!(
                "{} {}",
                crate::util::fmt_num(pf.factor),
                m.patterns.name_of(pf.pattern)
            )
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

const AXES: [&str; 3] = ["X", "Y", "Z"];

/// One-line description of a load case.
pub fn case_details(m: &Model, c: &LoadCase) -> String {
    let n = crate::util::fmt_num;
    match &c.kind {
        LoadCaseKind::LinearStatic { loads, use_pdelta } => {
            let mut s = pattern_factors(m, loads);
            if *use_pdelta {
                s.push_str("; P-Delta stiffness");
            }
            s
        }
        LoadCaseKind::Modal { modes, use_pdelta, target } => {
            let count = match target {
                None => format!("{modes} modes"),
                Some(t) => format!("modes to {} % mass (max {modes})", n(100.0 * t.ratio)),
            };
            format!(
                "{count}{}",
                if *use_pdelta {
                    "; P-Delta stiffness"
                } else {
                    ""
                }
            )
        }
        LoadCaseKind::ResponseSpectrum {
            modal_case,
            loads,
            modal_combination,
            directional_combination,
            damping,
            rules,
        } => {
            let mut extra = String::new();
            if let Some(s) = &rules.scaling {
                extra.push_str(&format!("; scaled to {} % of V", n(100.0 * s.ratio)));
            }
            if rules.torsion {
                extra.push_str("; accidental torsion");
            }
            let l: Vec<String> = loads
                .iter()
                .map(|l| {
                    format!(
                        "{} {} x {}",
                        AXES.get(l.direction).unwrap_or(&"?"),
                        m.spectra.name_of(l.function),
                        n(l.scale)
                    )
                })
                .collect();
            format!(
                "Modes of {}; {}; {}, {}; damping {}{extra}",
                m.cases.name_of(*modal_case),
                l.join(", "),
                modal_combination.label(),
                directional_combination.label(),
                n(*damping)
            )
        }
        LoadCaseKind::LinearTimeHistory {
            method,
            loads,
            steps,
            dt,
        } => {
            format!(
                "{}; {steps} steps of {} s; {} load(s)",
                method.label(),
                n(*dt),
                loads.len()
            )
        }
    }
}

fn combo_items(m: &Model, c: &Combination) -> String {
    c.items
        .iter()
        .map(|it| {
            format!(
                "{}*{}",
                crate::util::fmt_num(it.factor),
                m.source_name(it.source)
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The cells of a row in display units.
pub fn cells(ctx: &Ctx, obj: &Obj) -> Vec<String> {
    let m = ctx.model;
    let u = &ctx.units;
    let f = |si: f64, q: Quantity| fmt_quantity(si, q, u);
    let n = crate::util::fmt_num;
    match obj {
        Obj::AreaEdge(a, e) => vec![
            m.areas.name_of(*a).to_string(),
            format!("{}–{}", m.joints.name_of(e.joints[0]), m.joints.name_of(e.joints[1])),
            e.support.map(|s| s.describe()).unwrap_or_default(),
            e.support.map(|s| s.axes.label().to_string()).unwrap_or_default(),
            e.hinge.map(|h| h.describe()).unwrap_or_default(),
        ],
        Obj::Joint(j) => {
            let mut c = vec![
                j.name.clone(),
                f(j.position[0], Q::Length),
                f(j.position[1], Q::Length),
                f(j.position[2], Q::Length),
            ];
            c.extend(j.restraint.iter().map(|&r| fmt_bool(r)));
            c.push(
                j.diaphragm
                    .map(|d| m.diaphragms.name_of(d).to_string())
                    .unwrap_or_default(),
            );
            c.push(j.constraints.iter().map(|&k| m.constraints.name_of(k)).collect::<Vec<_>>().join(", "));
            c
        }
        Obj::Frame(fr) => {
            let len = match (m.joints.get(fr.joint_i), m.joints.get(fr.joint_j)) {
                (Some(a), Some(b)) => f(distance(a.position, b.position), Q::Length),
                _ => String::new(),
            };
            vec![
                fr.name.clone(),
                m.joints.name_of(fr.joint_i).to_string(),
                m.joints.name_of(fr.joint_j).to_string(),
                m.sections.name_of(fr.section).to_string(),
                f(fr.angle, Q::Angle),
                releases_summary(&fr.releases),
                f(fr.offsets.i, Q::Length),
                f(fr.offsets.j, Q::Length),
                n(fr.offsets.rigid_factor),
                len,
                super::columns::cardinal_label(fr.insertion.cardinal),
                super::columns::OFFSET_AXES[fr.insertion.local as usize].to_string(),
                f(fr.insertion.offset_i[0], Q::Length),
                f(fr.insertion.offset_i[1], Q::Length),
                f(fr.insertion.offset_i[2], Q::Length),
                f(fr.insertion.offset_j[0], Q::Length),
                f(fr.insertion.offset_j[1], Q::Length),
                f(fr.insertion.offset_j[2], Q::Length),
                fmt_bool(fr.insertion.transform_stiffness),
            ]
        }
        Obj::Area(a) => {
            let joints = a
                .joints
                .iter()
                .map(|&j| m.joints.name_of(j))
                .collect::<Vec<_>>()
                .join(", ");
            let area = if a.is_curved() {
                // With its arcs (the area of the model's object of that name).
                m.areas.find(&a.name).filter(|&id| m.areas[id].joints == a.joints).map(|id| f(m.area_size(id), Q::Area)).unwrap_or_default()
            } else if a.joints.iter().all(|&j| m.joints.contains(j)) {
                let pts: Vec<[f64; 3]> = a.joints.iter().map(|&j| m.joints[j].position).collect();
                f(polygon_area(&pts), Q::Area)
            } else {
                String::new()
            };
            vec![
                a.name.clone(),
                joints,
                m.shell_sections.name_of(a.section).to_string(),
                area,
            ]
        }
        Obj::Opening(o) => {
            let joints = o.joints.iter().map(|&j| m.joints.name_of(j)).collect::<Vec<_>>().join(", ");
            let (shape, area, cuts) = match o.joints.iter().map(|&j| m.joints.get(j).map(|x| x.position)).collect::<Option<Vec<_>>>() {
                Some(pts) if pts.len() >= 3 => {
                    let cuts = m.openings.find(&o.name).map(|id| m.opening_areas(id)).unwrap_or_default();
                    (opening_shape(&pts, u), f(polygon_area(&pts), Q::Area), cuts.iter().map(|&a| m.areas.name_of(a)).collect::<Vec<_>>().join(", "))
                }
                _ => (String::new(), String::new(), String::new()),
            };
            vec![o.name.clone(), joints, shape, area, cuts]
        }
        Obj::MemberSet(set) => {
            let frames = set.frames.iter().map(|&f| m.frames.name_of(f)).collect::<Vec<_>>().join(", ");
            let (length, continuity) = match keystone_core::groups::member_set::layout(m, &set.frames) {
                Ok(l) => (f(l.length, Q::Length), "OK".to_string()),
                Err(e) => (String::new(), e),
            };
            let sections: BTreeSet<SectionId> = set.frames.iter().filter_map(|&f| m.frames.get(f)).map(|f| f.section).collect();
            let section = match sections.len() {
                0 => String::new(),
                1 => m.sections.name_of(*sections.first().expect("one")).to_string(),
                _ => "varies".into(),
            };
            vec![set.name.clone(), frames, length, section, continuity]
        }
        Obj::Material(x) => vec![
            x.name.clone(),
            x.kind.label().into(),
            f(x.e, Q::Stress),
            n(x.nu),
            f(x.alpha, Q::ThermalCoefficient),
            f(x.unit_weight, Q::UnitWeight),
            f(x.unit_mass, Q::MassDensity),
            f(x.fy, Q::Stress),
            f(x.fu, Q::Stress),
            f(x.fc, Q::Stress),
        ],
        Obj::Section(s) => {
            let p = s.properties();
            // A tapered section: start … end values (joint i … joint j).
            let end = s.taper.as_ref().map(|t| t.end_shape(&s.shape).properties());
            let both = |q: Quantity, a: f64, b: Option<f64>| match b {
                Some(b) if fmt_quantity(a, q, u) != fmt_quantity(b, q, u) => format!("{} … {}", fmt_quantity(a, q, u), fmt_quantity(b, q, u)),
                _ => fmt_quantity(a, q, u),
            };
            let mut c = vec![
                s.name.clone(),
                m.materials.name_of(s.material).to_string(),
                s.shape.kind_label().to_string(),
            ];
            c.extend(
                dims(&s.shape)
                    .iter()
                    .map(|d| d.map(|v| f(v, Q::Length)).unwrap_or_default()),
            );
            c.extend([
                both(Q::Area, p.area, end.map(|e| e.area)),
                both(Q::Inertia, p.i33, end.map(|e| e.i33)),
                both(Q::Inertia, p.i22, end.map(|e| e.i22)),
                taper_text(s, u),
            ]);
            c
        }
        Obj::Shell(s) => vec![
            s.name.clone(),
            m.materials.name_of(s.material).to_string(),
            s.kind.label().into(),
            f(s.thickness, Q::Length),
            n(s.membrane_modifier),
            n(s.bending_modifier),
            s.type_label().into(),
            f(s.depth(), Q::Length),
            m.materials.get(s.material).map(|mat| f(s.weight_per_area(mat), Q::Pressure)).unwrap_or_default(),
        ],
        Obj::Pattern(p) => vec![p.name.clone(), p.kind.label().into(), n(p.self_weight)],
        Obj::JointLoad(l) => {
            let mut c = vec![
                m.patterns.name_of(l.pattern).to_string(),
                m.joints.name_of(l.joint).to_string(),
            ];
            c.extend(
                l.values
                    .iter()
                    .enumerate()
                    .map(|(k, &v)| f(v, if k < 3 { Q::Force } else { Q::Moment })),
            );
            // Global, joint local or the user system's name.
            c.push(with_owner(l.axes_label().into(), m.load_owner(l.pattern, l.generated), m));
            c
        }
        Obj::FrameLoad(l) => {
            let q = if l.joint_pattern.is_some() && l.kind.takes_joint_pattern() { Q::Dimensionless } else { frame_load_quantity(&l.kind) };
            let frames = ctx.load_frames(l);
            let mut c = vec![
                m.patterns.name_of(l.pattern).to_string(),
                if frames.len() > 1 { frame_list_text(m, &frames) } else { m.frames.name_of(l.frame).to_string() },
                frame_load_type(&l.kind).into(),
            ];
            // Relative distances whichever way the load stores them.
            let length = if m.frames.contains(l.frame) { m.frame_length(l.frame) } else { 1.0 };
            match l.relative_kind(length) {
                FrameLoadKind::Distributed {
                    direction,
                    start,
                    end,
                    value_start,
                    value_end,
                } => c.extend([
                    direction.label().into(),
                    n(start),
                    n(end),
                    f(value_start, q),
                    f(value_end, q),
                ]),
                FrameLoadKind::Point {
                    direction,
                    at,
                    value,
                } => c.extend([
                    direction.label().into(),
                    n(at),
                    String::new(),
                    f(value, q),
                    String::new(),
                ]),
                FrameLoadKind::PointMoment {
                    direction,
                    at,
                    value,
                } => c.extend([
                    direction.label().into(),
                    n(at),
                    String::new(),
                    f(value, q),
                    String::new(),
                ]),
                FrameLoadKind::Temperature { delta } => c.extend([
                    String::new(),
                    String::new(),
                    String::new(),
                    f(delta, q),
                    String::new(),
                ]),
                FrameLoadKind::TemperatureGradient { direction, delta } => c.extend([
                    direction.label().into(),
                    String::new(),
                    String::new(),
                    f(delta, q),
                    String::new(),
                ]),
                // Curvatures: the axis they turn about in the direction column.
                FrameLoadKind::Strain { strain, value } => c.extend([
                    match strain {
                        FrameStrain::Curvature2 => LoadDirection::Local2.label().into(),
                        FrameStrain::Curvature3 => LoadDirection::Local3.label().into(),
                        _ => String::new(),
                    },
                    String::new(),
                    String::new(),
                    f(value, q),
                    String::new(),
                ]),
            }
            c.push(q.label(u));
            c.push(with_owner(frame_load_options(l, m), m.load_owner(l.pattern, l.generated), m));
            c
        }
        Obj::FreeLoad(l) => {
            let q = free_load_quantity(l);
            let names = l.plane.axis_names();
            let pt = |p: [f64; 2]| format!("({}, {})", f(p[0], Q::Length), f(p[1], Q::Length));
            let position = match &l.shape {
                FreeShape::Point { at } => format!("{} {}", names[0..2].join(","), pt(*at)),
                FreeShape::Line { from, to } | FreeShape::Rectangle { from, to } => format!("{} to {}", pt(*from), pt(*to)),
                FreeShape::Circle { centre, radius } => format!("{}, r = {}", pt(*centre), f(*radius, Q::Length)),
                FreeShape::Polygon { points } => points.iter().map(|p| pt(*p)).collect::<Vec<_>>().join(" "),
            };
            let second = matches!(l.shape, FreeShape::Line { .. }) || (l.shape.is_surface() && !l.variation.is_uniform());
            let on = match (l.areas.len(), l.load_areas.len()) {
                (0, 0) => "every area hit".to_string(),
                _ => {
                    let mut parts: Vec<String> = Vec::new();
                    if !l.areas.is_empty() {
                        parts.push(format!("areas {}", l.areas.iter().map(|&a| m.areas.name_of(a)).collect::<Vec<_>>().join(", ")));
                    }
                    if !l.load_areas.is_empty() {
                        parts.push(format!("floor load areas {}", l.load_areas.iter().map(|&a| m.load_areas.name_of(a)).collect::<Vec<_>>().join(", ")));
                    }
                    parts.join("; ")
                }
            };
            let mut type_label = l.type_label();
            if l.projected && !matches!(l.shape, FreeShape::Point { .. }) {
                type_label.push_str(" (projected)");
            }
            vec![
                m.patterns.name_of(l.pattern).to_string(),
                type_label,
                {
                    let plane = ["XY", "YZ", "XZ"][FreePlane::ALL.iter().position(|&p| p == l.plane).unwrap_or(0)];
                    l.system.as_ref().map_or(plane.to_string(), |s| format!("{plane} of {s}"))
                },
                position,
                f(l.values[0], q),
                if second { f(l.values[1], q) } else { String::new() },
                l.direction.label().into(),
                if matches!(l.shape, FreeShape::Rectangle { .. }) { f(l.rotation, Q::Angle) } else { String::new() },
                on,
                q.label(u),
                l.comment.clone(),
            ]
        }
        Obj::AreaLoad(l) => {
            let q = if l.joint_pattern.is_some() && l.kind.takes_joint_pattern() { Q::Dimensionless } else { area_load_quantity(&l.kind) };
            let mut c = vec![
                m.patterns.name_of(l.pattern).to_string(),
                m.areas.name_of(l.area).to_string(),
            ];
            match l.kind {
                AreaLoadKind::Uniform { direction, value } => c.extend([
                    AREA_LOAD_TYPES[0].into(),
                    direction.label().into(),
                    f(value, q),
                ]),
                AreaLoadKind::Temperature { delta } => {
                    c.extend([AREA_LOAD_TYPES[1].into(), String::new(), f(delta, q)])
                }
                // The three values; points and values are edited in Assign › Area loads….
                AreaLoadKind::Linear { direction, values, .. } => c.extend([
                    AREA_LOAD_TYPES[2].into(),
                    direction.label().into(),
                    values.map(|v| f(v, q)).join(" / "),
                ]),
                AreaLoadKind::Hydrostatic { direction, unit_weight, .. } => c.extend([
                    AREA_LOAD_TYPES[3].into(),
                    direction.label().into(),
                    f(unit_weight, q),
                ]),
                // The values from the top down; their heights are in the options.
                AreaLoadKind::ZProfile { direction, ref points } => c.extend([
                    AREA_LOAD_TYPES[11].into(),
                    direction.label().into(),
                    points.iter().map(|p| f(p[1], q)).collect::<Vec<_>>().join(" / "),
                ]),
                AreaLoadKind::TemperatureGradient { delta } | AreaLoadKind::Strain { value: delta, .. } => c.extend([
                    AREA_LOAD_TYPES[area_load_type_index(&l.kind)].into(),
                    String::new(),
                    f(delta, q),
                ]),
            }
            c.push(q.label(u));
            c.push(with_owner(area_load_options(l, u, m), m.pattern_owner(l.pattern), m));
            c
        }
        Obj::Group(g) => {
            let o = &g.objects;
            let list = |names: Vec<&str>| names.join(", ");
            vec![
                g.name.clone(),
                group_colour_text(g.color),
                list(o.joints.iter().map(|&x| m.joints.name_of(x)).collect()),
                list(o.frames.iter().map(|&x| m.frames.name_of(x)).collect()),
                list(o.areas.iter().map(|&x| m.areas.name_of(x)).collect()),
                list(o.load_areas.iter().map(|&x| m.load_areas.name_of(x)).collect()),
                list(o.member_sets.iter().map(|&x| m.member_sets.name_of(x)).collect()),
                list(o.openings.iter().map(|&x| m.openings.name_of(x)).collect()),
                o.summary(),
            ]
        }
        Obj::LoadArea(a) => {
            let (dist, angle) = match a.distribution {
                Distribution::TwoWay => (LOAD_AREA_DISTRIBUTIONS[0], String::new()),
                Distribution::OneWay { angle } => (LOAD_AREA_DISTRIBUTIONS[1], f(angle, Q::Angle)),
                Distribution::Tributary => (LOAD_AREA_DISTRIBUTIONS[2], String::new()),
            };
            let area = keystone_loads::area_to_frame::layout::Layout::new(m, a).map(|l| f(l.area, Q::Area)).unwrap_or_default();
            vec![
                a.name.clone(),
                a.joints.iter().map(|&j| m.joints.name_of(j)).collect::<Vec<_>>().join(", "),
                dist.into(),
                angle,
                load_area_loads_text(a, m, u),
                area,
            ]
        }
        Obj::Case(c) => vec![c.name.clone(), c.type_label().into(), case_details(m, c)],
        Obj::Combo(c) => vec![c.name.clone(), c.kind.label().into(), combo_items(m, c)],
        Obj::Storey(s) => vec![
            s.name.clone(),
            f(s.elevation, Q::Length),
            f(s.height, Q::Length),
            s.diaphragm.map(|d| m.diaphragms.name_of(d).to_string()).unwrap_or_default(),
        ],
        Obj::SectionCut(c) => match &c.definition {
            CutDefinition::Group { group, reverse } => {
                let mut v = vec![c.name.clone(), CUT_TYPES[0].into(), m.groups.name_of(*group).to_string(), fmt_bool(*reverse)];
                v.extend(std::iter::repeat_n(String::new(), 6));
                v
            }
            CutDefinition::Plane { point, normal, negative, .. } => {
                let mut v = vec![c.name.clone(), CUT_TYPES[1].into(), String::new(), fmt_bool(*negative)];
                v.extend(point.iter().map(|&x| f(x, Q::Length)));
                v.extend(normal.iter().map(|&x| n(x)));
                v
            }
        },
        Obj::Seismic(s) => generated_cells(ctx, "Seismic", s.code.label(), s.directions, s.base_elevation, &s.patterns, &s.cases),
        Obj::Wind(w) => generated_cells(ctx, "Wind", w.code.label(), w.directions, w.base_elevation, &w.patterns, &w.cases),
    }
}

/// How a frame section varies along the member: "Uniform", or for a
/// tapered section its shape at joint i and at joint j by their outline
/// (depth × width) and the number of segments: "Tapered: 600 × 300 to 300 ×
/// 300 mm (1 segment)" (the dimension columns show the shape at joint i).
pub fn taper_text(s: &FrameSection, u: &UnitSystem) -> String {
    let Some(t) = &s.taper else { return "Uniform".into() };
    let q = Q::SectionDimension;
    let dims = |shape: &SectionShape| {
        let (d, w) = shape.outline();
        format!("{} × {}", u.format(q, d), u.format(q, w))
    };
    let n = t.segments.len();
    format!(
        "Tapered: {} to {} {} ({} segment{})",
        dims(&s.shape),
        dims(t.end_shape(&s.shape)),
        u.label(q),
        n,
        if n == 1 { "" } else { "s" }
    )
}

/// How an opening's corners read: "Rectangle 1.200 × 0.800 m" for four
/// corners at right angles, else "Polygon (n corners)".
pub fn opening_shape(pts: &[[f64; 3]], u: &UnitSystem) -> String {
    let d = |a: [f64; 3], b: [f64; 3]| [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    if pts.len() == 4 {
        let sides: Vec<[f64; 3]> = (0..4).map(|k| d(pts[k], pts[(k + 1) % 4])).collect();
        let len: Vec<f64> = sides.iter().map(|s| dot(*s, *s).sqrt()).collect();
        let square = (0..4).all(|k| dot(sides[k], sides[(k + 1) % 4]).abs() <= 1e-9 * len[k] * len[(k + 1) % 4]);
        if square {
            return format!("Rectangle {} × {}", fmt_quantity(len[0], Q::Length, u), fmt_quantity(len[1], Q::Length, u));
        }
    }
    format!("Polygon ({} corners)", pts.len())
}

/// A group colour as "#RRGGBB".
pub fn group_colour_text(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// Every row of an input table.
pub fn build_rows(ctx: &Ctx, t: TableId) -> Vec<Row> {
    let m = ctx.model;
    let row = |key: RowKey, obj: Obj| Row {
        key,
        obj: obj_ref(key, &obj),
        cells: cells(ctx, &obj),
    };
    match t {
        TableId::Joints => m
            .joints
            .iter()
            .map(|(id, v)| row(RowKey::Joint(id), Obj::Joint(v.clone())))
            .collect(),
        TableId::AreaEdges => m
            .areas
            .iter()
            .flat_map(|(id, a)| a.edges.iter().enumerate().map(move |(k, e)| (id, k, *e)))
            .map(|(id, k, e)| row(RowKey::AreaEdge(id, k as u32), Obj::AreaEdge(id, e)))
            .collect(),
        TableId::Frames => m
            .frames
            .iter()
            .map(|(id, v)| row(RowKey::Frame(id), Obj::Frame(v.clone())))
            .collect(),
        TableId::Areas => m
            .areas
            .iter()
            .map(|(id, v)| row(RowKey::Area(id), Obj::Area(v.clone())))
            .collect(),
        TableId::Openings => m
            .openings
            .iter()
            .map(|(id, v)| row(RowKey::Opening(id), Obj::Opening(v.clone())))
            .collect(),
        TableId::MemberSets => m
            .member_sets
            .iter()
            .map(|(id, v)| row(RowKey::MemberSet(id), Obj::MemberSet(v.clone())))
            .collect(),
        TableId::Groups => m
            .groups
            .iter()
            .map(|(id, v)| row(RowKey::Group(id), Obj::Group(v.clone())))
            .collect(),
        TableId::Materials => m
            .materials
            .iter()
            .map(|(id, v)| row(RowKey::Material(id), Obj::Material(v.clone())))
            .collect(),
        TableId::FrameSections => m
            .sections
            .iter()
            .map(|(id, v)| row(RowKey::Section(id), Obj::Section(v.clone())))
            .collect(),
        TableId::ShellSections => m
            .shell_sections
            .iter()
            .map(|(id, v)| row(RowKey::Shell(id), Obj::Shell(v.clone())))
            .collect(),
        TableId::Patterns => m
            .patterns
            .iter()
            .map(|(id, v)| row(RowKey::Pattern(id), Obj::Pattern(v.clone())))
            .collect(),
        TableId::JointLoads => m
            .joint_loads
            .iter()
            .enumerate()
            .map(|(k, v)| row(RowKey::JointLoad(k), Obj::JointLoad(v.clone())))
            .collect(),
        // A load on a list of frames is one row (its first copy).
        TableId::FrameLoads => m
            .frame_load_entries()
            .into_iter()
            .map(|e| row(RowKey::FrameLoad(e.first()), Obj::FrameLoad(m.frame_loads[e.first()].clone())))
            .collect(),
        TableId::FreeLoads => m
            .free_loads
            .iter()
            .enumerate()
            .map(|(k, v)| row(RowKey::FreeLoad(k), Obj::FreeLoad(v.clone())))
            .collect(),
        TableId::AreaLoads => m
            .area_loads
            .iter()
            .enumerate()
            .map(|(k, v)| row(RowKey::AreaLoad(k), Obj::AreaLoad(v.clone())))
            .collect(),
        TableId::LoadAreas => m
            .load_areas
            .iter()
            .map(|(id, v)| row(RowKey::LoadArea(id), Obj::LoadArea(v.clone())))
            .collect(),
        TableId::Cases => m
            .cases
            .iter()
            .map(|(id, v)| row(RowKey::Case(id), Obj::Case(v.clone())))
            .collect(),
        TableId::Combos => m
            .combos
            .iter()
            .map(|(id, v)| row(RowKey::Combo(id), Obj::Combo(v.clone())))
            .collect(),
        TableId::Storeys => m
            .storeys_bottom_up()
            .into_iter()
            .map(|(id, v)| row(RowKey::Storey(id), Obj::Storey(v.clone())))
            .collect(),
        TableId::SectionCuts => m
            .section_cuts
            .iter()
            .map(|(id, v)| row(RowKey::SectionCut(id), Obj::SectionCut(v.clone())))
            .collect(),
        TableId::GeneratedLoads => {
            let mut v = Vec::new();
            if let Some(s) = &m.seismic {
                v.push(row(RowKey::Generated(0), Obj::Seismic(Box::new(s.clone()))));
            }
            if let Some(w) = &m.wind {
                v.push(row(RowKey::Generated(1), Obj::Wind(Box::new(w.clone()))));
            }
            v
        }
        TableId::Result(_) => Vec::new(),
    }
}

/// Cells of a generated seismic or wind load definition (read-only).
fn generated_cells(
    ctx: &Ctx,
    kind: &str,
    code: &str,
    directions: [bool; 2],
    base: Option<f64>,
    patterns: &[PatternId],
    cases: &[CaseId],
) -> Vec<String> {
    let m = ctx.model;
    let dirs: Vec<&str> = ["X", "Y"].into_iter().zip(directions).filter(|d| d.1).map(|d| d.0).collect();
    let base = base.map_or("lowest support".to_string(), |z| fmt_quantity(z, Q::Length, &ctx.units));
    let list = |names: Vec<&str>| names.join(", ");
    vec![
        kind.to_string(),
        code.to_string(),
        dirs.join(", "),
        base,
        list(patterns.iter().map(|&p| m.patterns.name_of(p)).collect()),
        list(cases.iter().map(|&c| m.cases.name_of(c)).collect()),
    ]
}
