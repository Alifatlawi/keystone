//! New rows (defaults, from the selection) and deleting rows with the cascading rules.

use super::*;

/// A new object for a table, with default values (named `name` when given).
pub fn new_default(ctx: &Ctx, t: TableId, name: Option<String>) -> Result<Obj, String> {
    let m = ctx.model;
    let first_material = || {
        m.materials
            .first_id()
            .ok_or_else(|| "define a material first".to_string())
    };
    let first_pattern = || {
        m.patterns
            .first_id()
            .ok_or_else(|| "define a load pattern first".to_string())
    };
    let obj = match t {
        TableId::Joints => Obj::Joint(Joint::new(
            name.clone().unwrap_or_else(|| m.joints.next_numeric_name()),
            [0.0; 3],
        )),
        TableId::Frames => {
            let j = m.joints.first_id().ok_or("add joints first")?;
            let section = m
                .sections
                .first_id()
                .ok_or("define a frame section first")?;
            Obj::Frame(Frame {
                name: m.frames.next_numeric_name(),
                joint_i: j,
                joint_j: j,
                section,
                angle: 0.0,
                releases: Releases::NONE,
                offsets: EndOffsets::default(),
                auto_select: None,
                insertion: Default::default(),
                modifiers: None,
                axes_reference: None,
                line_spring: None,
                release_type: None,
                modifier_set: None,
                curve: None,
            })
        }
        TableId::Areas => {
            let section = m
                .shell_sections
                .first_id()
                .ok_or("define a shell section first")?;
            Obj::Area(Area {
                name: m.areas.next_numeric_name(),
                joints: Vec::new(),
                section,
                modifiers: None,
                mesh: None,
                springs: None,
                modifier_set: None,
                curves: Vec::new(),
                edges: Vec::new(),
            })
        }
        // Corners come from the selection (Add row) or the Joints cell.
        TableId::Openings => Obj::Opening(Opening { name: m.openings.next_numeric_name(), joints: Vec::new() }),
        TableId::MemberSets => Obj::MemberSet(MemberSet {
            name: (1..)
                .map(|n| format!("MS{n}"))
                .find(|n| m.member_sets.find(n).is_none())
                .expect("a free name"),
            frames: Vec::new(),
        }),
        TableId::Groups => Obj::Group(keystone_core::groups::Group::new(
            (1..).map(|n| format!("G{n}")).find(|n| m.groups.find(n).is_none()).expect("a free name"),
            m.next_group_color(),
        )),
        TableId::Materials => Obj::Material(Material::steel(
            m.materials.unique_name("STEEL"),
            345.0e6,
            450.0e6,
        )),
        TableId::FrameSections => Obj::Section(FrameSection::new(
            m.sections.unique_name("FSEC"),
            first_material()?,
            SectionShape::Rectangle {
                depth: 0.5,
                width: 0.3,
            },
        )),
        TableId::ShellSections => Obj::Shell(ShellSection::new(
            m.shell_sections.unique_name("SHELL"),
            first_material()?,
            ShellKind::Shell,
            0.2,
        )),
        TableId::Patterns => Obj::Pattern(LoadPattern {
            name: m.patterns.unique_name("PATTERN"),
            kind: PatternType::Other,
            self_weight: 0.0,
            notional: None,
            action: None,
        }),
        TableId::JointLoads => Obj::JointLoad(JointLoad {
            pattern: first_pattern()?,
            joint: m.joints.first_id().ok_or("add joints first")?,
            values: [0.0; 6],
            generated: None,
            local: false,
            system: None,
        }),
        TableId::FrameLoads => Obj::FrameLoad(FrameLoad {
            pattern: first_pattern()?,
            frame: m.frames.first_id().ok_or("add frames first")?,
            kind: FrameLoadKind::uniform(LoadDirection::Gravity, 0.0),
            generated: None,
            absolute: false,
            projected: false,
            joint_pattern: None,
            list: None,
            system: None,
        }),
        TableId::AreaLoads => Obj::AreaLoad(AreaLoad {
            pattern: first_pattern()?,
            area: m.areas.first_id().ok_or("add areas first")?,
            kind: AreaLoadKind::Uniform {
                direction: LoadDirection::Gravity,
                value: 0.0,
            },
            projected: false,
            joint_pattern: None,
            system: None,
        }),
        // Corners come from the selection (Add row) or the Joints cell.
        TableId::LoadAreas => Obj::LoadArea(LoadArea::new(m.load_areas.next_numeric_name(), Vec::new(), Distribution::TwoWay, Vec::new())),
        TableId::Combos => Obj::Combo(Combination {
            name: m.combos.unique_name("COMB"),
            kind: ComboType::LinearAdd,
            items: Vec::new(),
        }),
        TableId::Storeys => {
            // A storey on top of the highest one, as high as it.
            let top = m.storeys_bottom_up().last().map(|(_, s)| (s.elevation, s.height));
            let (z, h) = top.map_or((3.0, 3.0), |(z, h)| (z + h, h));
            Obj::Storey(Storey { name: m.storeys.unique_name("STOREY"), elevation: z, height: h, diaphragm: None, similar_to: None })
        }
        TableId::SectionCuts => Obj::SectionCut(SectionCut::horizontal(m.section_cuts.unique_name("SCUT"), 0.0)),
        TableId::AreaEdges => {
            return Err("line supports and hinges are assigned in Assign › Area › Area edges…".into());
        }
        TableId::GeneratedLoads => {
            return Err("seismic and wind loads are generated in Define › Seismic loads… and Wind loads…".into());
        }
        TableId::FreeLoads => {
            return Err("free loads are added in Assign › Free loads…".into());
        }
        TableId::Cases | TableId::Result(_) => {
            return Err("rows cannot be added to this table".into());
        }
    };
    let mut obj = obj;
    if let Some(n) = name {
        set_name(&mut obj, n);
    }
    Ok(obj)
}

/// Orders 3 or 4 corner joints around their centroid so they form a polygon.
pub fn order_corners(m: &Model, joints: &mut [JointId]) {
    if joints.len() < 3 {
        return;
    }
    let p: Vec<[f64; 3]> = joints.iter().map(|&j| m.joints[j].position).collect();
    let sub = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let n = p.len() as f64;
    let c = [
        p.iter().map(|x| x[0]).sum::<f64>() / n,
        p.iter().map(|x| x[1]).sum::<f64>() / n,
        p.iter().map(|x| x[2]).sum::<f64>() / n,
    ];
    let u = sub(p[1], p[0]);
    let normal = (2..p.len())
        .map(|k| cross(u, sub(p[k], p[0])))
        .max_by(|a, b| dot(*a, *a).total_cmp(&dot(*b, *b)))
        .unwrap();
    let v = cross(normal, u);
    let mut order: Vec<(f64, JointId)> = joints
        .iter()
        .zip(&p)
        .map(|(&j, &x)| (dot(sub(x, c), v).atan2(dot(sub(x, c), u)), j))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (slot, (_, j)) in joints.iter_mut().zip(order) {
        *slot = j;
    }
}

/// New rows for the "Add row" button: built from the selection where the
/// table needs objects (frames between two selected joints, an area on 3 or 4
/// selected joints, loads on the selected objects).
pub fn rows_to_add(
    ctx: &Ctx,
    t: TableId,
    sel: &keystone_core::edit::Selection,
    pattern: Option<PatternId>,
    section: Option<SectionId>,
    shell: Option<ShellSectionId>,
) -> Result<Vec<Obj>, String> {
    let m = ctx.model;
    let pattern = pattern
        .filter(|&p| m.patterns.contains(p))
        .or_else(|| m.patterns.first_id());
    Ok(match t {
        TableId::Frames => {
            let js: Vec<JointId> = sel.joints.iter().copied().collect();
            if js.len() != 2 {
                return Err("select exactly two joints to add a frame between them".into());
            }
            let section = section
                .filter(|&s| m.sections.contains(s))
                .or_else(|| m.sections.first_id())
                .ok_or("define a frame section first")?;
            let mut f = new_default(ctx, t, None)?;
            if let Obj::Frame(fr) = &mut f {
                (fr.joint_i, fr.joint_j, fr.section) = (js[0], js[1], section);
            }
            vec![f]
        }
        TableId::Areas => {
            let mut js: Vec<JointId> = sel.joints.iter().copied().collect();
            if !(3..=4).contains(&js.len()) {
                return Err("select 3 or 4 joints to add an area on them".into());
            }
            order_corners(m, &mut js);
            let mut a = new_default(ctx, t, None)?;
            if let Obj::Area(ar) = &mut a {
                ar.joints = js;
                if let Some(s) = shell.filter(|&s| m.shell_sections.contains(s)) {
                    ar.section = s;
                }
            }
            vec![a]
        }
        TableId::LoadAreas => {
            let mut js: Vec<JointId> = sel.joints.iter().copied().collect();
            if js.len() < 3 {
                return Err("select the corner joints (3 or more) of the floor load area first, or draw it with Draw › Floor load area".into());
            }
            order_corners(m, &mut js);
            let mut a = new_default(ctx, t, None)?;
            if let Obj::LoadArea(la) = &mut a {
                la.joints = js;
            }
            vec![a]
        }
        TableId::Openings => {
            let mut js: Vec<JointId> = sel.joints.iter().copied().collect();
            if js.len() < 3 {
                return Err("select the corner joints (3 or more) of the opening first, or draw it with Draw › Opening".into());
            }
            order_corners(m, &mut js);
            let mut o = new_default(ctx, t, None)?;
            if let Obj::Opening(op) = &mut o {
                op.joints = js;
            }
            vec![o]
        }
        TableId::MemberSets => {
            let chain = keystone_core::groups::member_set::order_chain(m, &sel.frames)
                .map_err(|e| format!("select the frames of one continuous member: {e}"))?;
            let mut set = new_default(ctx, t, None)?;
            if let Obj::MemberSet(s) = &mut set {
                s.frames = chain;
            }
            vec![set]
        }
        TableId::Groups => {
            // A new group of the selected objects.
            let mut g = new_default(ctx, t, None)?;
            if let Obj::Group(g) = &mut g {
                g.objects = keystone_core::groups::ObjectSet {
                    joints: sel.joints.clone(),
                    frames: sel.frames.clone(),
                    areas: sel.areas.clone(),
                    load_areas: sel.load_areas.clone(),
                    member_sets: Default::default(),
                    openings: sel.openings.clone(),
                };
            }
            vec![g]
        }
        TableId::JointLoads | TableId::FrameLoads | TableId::AreaLoads => {
            let pattern = pattern.ok_or("define a load pattern first")?;
            if let Some(o) = m.pattern_owner(pattern) {
                return Err(format!("pattern {} is {}; choose another pattern", m.patterns.name_of(pattern), o.read_only_reason(m)));
            }
            let rows: Vec<Obj> = match t {
                TableId::JointLoads => sel
                    .joints
                    .iter()
                    .map(|&joint| {
                        Obj::JointLoad(JointLoad {
                            pattern,
                            joint,
                            values: [0.0; 6],
                            generated: None,
                            local: false,
                            system: None,
                        })
                    })
                    .collect(),
                TableId::FrameLoads => sel
                    .frames
                    .iter()
                    .map(|&frame| {
                        Obj::FrameLoad(FrameLoad {
                            pattern,
                            frame,
                            kind: FrameLoadKind::uniform(LoadDirection::Gravity, 0.0),
                            generated: None,
                            absolute: false,
                            projected: false,
                            joint_pattern: None,
                            list: None,
                            system: None,
                        })
                    })
                    .collect(),
                _ => sel
                    .areas
                    .iter()
                    .map(|&area| {
                        Obj::AreaLoad(AreaLoad {
                            pattern,
                            area,
                            kind: AreaLoadKind::Uniform {
                                direction: LoadDirection::Gravity,
                                value: 0.0,
                            },
                            projected: false,
                            joint_pattern: None,
                            system: None,
                        })
                    })
                    .collect(),
            };
            if rows.is_empty() {
                let what = match t {
                    TableId::JointLoads => "joints",
                    TableId::FrameLoads => "frames",
                    _ => "areas",
                };
                return Err(format!("select the {what} to load first"));
            }
            rows
        }
        _ => vec![new_default(ctx, t, None)?],
    })
}

/// Why a row cannot be deleted, if it cannot.
pub fn delete_blocker(m: &Model, key: RowKey) -> Option<&'static str> {
    match key {
        RowKey::Material(id) if m.material_in_use(id) => Some("is used by a section"),
        RowKey::Section(id) if m.section_in_use(id) => Some("is used by frames"),
        RowKey::Shell(id) if m.shell_section_in_use(id) => Some("is used by areas"),
        RowKey::Group(id) if m.section_cuts.values().any(|c| matches!(c.definition, CutDefinition::Group { group, .. } if group == id)) => {
            Some("is used by a section cut")
        }
        RowKey::Result(_) => Some("is a result"),
        RowKey::JointLoad(_) | RowKey::FrameLoad(_) | RowKey::AreaLoad(_) if row_owner(m, key).is_some() => {
            Some("is a generated load (change or delete its generator, or Define › Disconnect generated loads… first)")
        }
        _ => None,
    }
}

/// Deletes rows with the model's cascading rules (joints take their frames,
/// areas and loads along; patterns their loads; ...).
pub fn delete_rows(m: &mut Model, keys: &[RowKey]) {
    let mut joints = BTreeSet::new();
    let mut frames = BTreeSet::new();
    let mut areas = BTreeSet::new();
    let mut load_areas = BTreeSet::new();
    let mut openings = BTreeSet::new();
    let mut loads: [Vec<usize>; 4] = Default::default();
    // Edge assignments: by area, the positions to drop (before any cascade).
    let mut edges: std::collections::BTreeMap<AreaId, BTreeSet<u32>> = std::collections::BTreeMap::new();
    for &k in keys {
        if let RowKey::AreaEdge(a, i) = k {
            edges.entry(a).or_default().insert(i);
        }
    }
    for (a, drop) in edges {
        if let Some(area) = m.areas.get_mut(a) {
            let mut k = 0;
            area.edges.retain(|_| {
                k += 1;
                !drop.contains(&(k - 1))
            });
        }
    }
    for &k in keys {
        match k {
            RowKey::Joint(id) => {
                joints.insert(id);
            }
            RowKey::Frame(id) => {
                frames.insert(id);
            }
            RowKey::Area(id) => {
                areas.insert(id);
            }
            RowKey::LoadArea(id) => {
                load_areas.insert(id);
            }
            RowKey::Opening(id) => {
                openings.insert(id);
            }
            RowKey::JointLoad(i) => loads[0].push(i),
            // A load on a list of frames is one row: delete all of its copies.
            RowKey::FrameLoad(i) => match m.frame_load_entry_of(i) {
                Some(e) => loads[1].extend(e.members),
                None => loads[1].push(i),
            },
            RowKey::AreaLoad(i) => loads[2].push(i),
            RowKey::FreeLoad(i) => loads[3].push(i),
            _ => {}
        }
    }
    // Loads first: their indices refer to the lists before any cascade.
    fn remove<T: Clone>(v: &mut PVec<T>, idx: &mut [usize]) {
        let drop: BTreeSet<usize> = idx.iter().copied().collect();
        let mut k = 0;
        v.retain(|_| {
            k += 1;
            !drop.contains(&(k - 1))
        });
    }
    let [jl, fl, al, fr] = &mut loads;
    remove(&mut m.joint_loads, jl);
    remove(&mut m.frame_loads, fl);
    remove(&mut m.area_loads, al);
    m.delete_load_areas(&load_areas);
    m.delete_openings(&openings);
    remove(&mut m.free_loads, fr);
    m.delete_areas(&areas);
    m.delete_frames(&frames);
    m.delete_joints(&joints);
    for &k in keys {
        match k {
            RowKey::Material(id) => {
                m.materials.remove(id);
            }
            RowKey::Section(id) => m.delete_section(id),
            RowKey::Shell(id) => {
                m.shell_sections.remove(id);
            }
            RowKey::Pattern(id) => m.delete_pattern(id),
            RowKey::Case(id) if m.cases.contains(id) => m.delete_case(id),
            RowKey::Combo(id) => m.delete_combo(id),
            RowKey::MemberSet(id) => m.delete_member_set(id),
            RowKey::Group(id) => {
                m.groups.remove(id);
            }
            RowKey::Storey(id) => {
                m.storeys.remove(id);
            }
            RowKey::SectionCut(id) => {
                m.section_cuts.remove(id);
            }
            _ => {}
        }
    }
}
