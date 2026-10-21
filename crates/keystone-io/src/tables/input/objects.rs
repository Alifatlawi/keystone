//! Row keys, the model objects behind rows, and reading and writing them.

use super::*;

/// Identifies the model object behind a row. Loads are stored in lists and are
/// identified by their position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RowKey {
    Joint(JointId),
    Frame(FrameId),
    Area(AreaId),
    Opening(OpeningId),
    /// Edge assignment `.1` (its position in the area's list) of area `.0`.
    AreaEdge(AreaId, u32),
    MemberSet(MemberSetId),
    Group(GroupId),
    Material(MaterialId),
    Section(SectionId),
    Shell(ShellSectionId),
    Pattern(PatternId),
    JointLoad(usize),
    FrameLoad(usize),
    AreaLoad(usize),
    LoadArea(LoadAreaId),
    FreeLoad(usize),
    Case(CaseId),
    Combo(ComboId),
    Storey(StoreyId),
    SectionCut(SectionCutId),
    /// The seismic (0) or wind (1) load definition.
    Generated(u8),
    /// A row of a result table.
    Result(usize),
}

impl RowKey {
    /// The stable identifier of the row's object: its id in the model, kept
    /// for the object's life (through renames, edits, saving and loading)
    /// and never given to another object. Loads, area edges, generated
    /// loads and result rows have none (they are numbered by position).
    pub fn stable_id(self) -> Option<u32> {
        Some(match self {
            Self::Joint(id) => id.0,
            Self::Frame(id) => id.0,
            Self::Area(id) => id.0,
            Self::Opening(id) => id.0,
            Self::MemberSet(id) => id.0,
            Self::Group(id) => id.0,
            Self::Material(id) => id.0,
            Self::Section(id) => id.0,
            Self::Shell(id) => id.0,
            Self::Pattern(id) => id.0,
            Self::LoadArea(id) => id.0,
            Self::Case(id) => id.0,
            Self::Combo(id) => id.0,
            Self::Storey(id) => id.0,
            Self::SectionCut(id) => id.0,
            Self::AreaEdge(..) | Self::JointLoad(_) | Self::FrameLoad(_) | Self::AreaLoad(_) | Self::FreeLoad(_) | Self::Generated(_) | Self::Result(_) => {
                return None;
            }
        })
    }
}

/// A joint, frame, area or opening that a row is about (for selection).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjRef {
    Joint(JointId),
    Frame(FrameId),
    Area(AreaId),
    Opening(OpeningId),
}

/// A copy of the object behind a row.
#[derive(Debug, Clone, PartialEq)]
pub enum Obj {
    Joint(Joint),
    Frame(Frame),
    Area(Area),
    Opening(Opening),
    AreaEdge(AreaId, AreaEdge),
    MemberSet(MemberSet),
    Group(keystone_core::groups::Group),
    Material(Material),
    Section(FrameSection),
    Shell(ShellSection),
    Pattern(LoadPattern),
    JointLoad(JointLoad),
    FrameLoad(FrameLoad),
    AreaLoad(AreaLoad),
    LoadArea(LoadArea),
    FreeLoad(FreeLoad),
    Case(LoadCase),
    Combo(Combination),
    Storey(Storey),
    SectionCut(SectionCut),
    Seismic(Box<keystone_core::loads::seismic::SeismicLoads>),
    Wind(Box<keystone_core::loads::wind::WindLoads>),
}

/// One displayed row.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub key: RowKey,
    /// The joint, frame or area the row is about.
    pub obj: Option<ObjRef>,
    pub cells: Vec<String>,
}

/// Read access to the model with fast name lookups for the large arenas.
pub struct Ctx<'a> {
    pub model: &'a Model,
    pub units: UnitSystem,
    joints: OnceCell<HashMap<&'a str, JointId>>,
    frames: OnceCell<HashMap<&'a str, FrameId>>,
    areas: OnceCell<HashMap<&'a str, AreaId>>,
    /// Frame loads by list number (loads on a list of frames).
    frame_lists: OnceCell<HashMap<u32, Vec<usize>>>,
}

fn index<I: EntityId, T: Named>(arena: &Arena<I, T>) -> HashMap<&str, I> {
    let mut map = HashMap::with_capacity(arena.len());
    for (id, v) in arena.iter() {
        map.entry(v.name()).or_insert(id);
    }
    map
}

impl<'a> Ctx<'a> {
    pub fn new(model: &'a Model) -> Self {
        Self {
            model,
            units: model.display_units,
            joints: OnceCell::new(),
            frames: OnceCell::new(),
            areas: OnceCell::new(),
            frame_lists: OnceCell::new(),
        }
    }

    /// The frames a frame load acts on: its own, or those of its list
    /// (the copies with the same contents).
    pub fn load_frames(&self, l: &FrameLoad) -> Vec<FrameId> {
        let Some(list) = l.list else { return vec![l.frame] };
        let lists = self.frame_lists.get_or_init(|| {
            let mut map: HashMap<u32, Vec<usize>> = HashMap::new();
            for (k, x) in self.model.frame_loads.iter().enumerate() {
                if let Some(n) = x.list {
                    map.entry(n).or_default().push(k);
                }
            }
            map
        });
        let frames: Vec<FrameId> = lists
            .get(&list)
            .map(|v| v.iter().map(|&k| &self.model.frame_loads[k]).filter(|x| x.same_contents(l)).map(|x| x.frame).collect())
            .unwrap_or_default();
        if frames.is_empty() { vec![l.frame] } else { frames }
    }

    pub fn joint(&self, name: &str) -> Option<JointId> {
        self.joints
            .get_or_init(|| index(&self.model.joints))
            .get(name.trim())
            .copied()
    }

    pub fn frame(&self, name: &str) -> Option<FrameId> {
        self.frames
            .get_or_init(|| index(&self.model.frames))
            .get(name.trim())
            .copied()
    }

    pub fn area(&self, name: &str) -> Option<AreaId> {
        self.areas
            .get_or_init(|| index(&self.model.areas))
            .get(name.trim())
            .copied()
    }

    /// The row of a named table with this name.
    pub fn find(&self, t: TableId, name: &str) -> Option<RowKey> {
        let m = self.model;
        let n = name.trim();
        match t {
            TableId::Joints => self.joint(n).map(RowKey::Joint),
            TableId::Frames => self.frame(n).map(RowKey::Frame),
            TableId::Areas => self.area(n).map(RowKey::Area),
            TableId::MemberSets => m.member_sets.find(n).map(RowKey::MemberSet),
            TableId::Openings => m.openings.find(n).map(RowKey::Opening),
            TableId::Groups => m.groups.find(n).map(RowKey::Group),
            TableId::Materials => m.materials.find(n).map(RowKey::Material),
            TableId::FrameSections => m.sections.find(n).map(RowKey::Section),
            TableId::ShellSections => m.shell_sections.find(n).map(RowKey::Shell),
            TableId::Patterns => m.patterns.find(n).map(RowKey::Pattern),
            TableId::Cases => m.cases.find(n).map(RowKey::Case),
            TableId::Combos => m.combos.find(n).map(RowKey::Combo),
            TableId::Storeys => m.storeys.find(n).map(RowKey::Storey),
            TableId::LoadAreas => m.load_areas.find(n).map(RowKey::LoadArea),
            TableId::SectionCuts => m.section_cuts.find(n).map(RowKey::SectionCut),
            _ => None,
        }
    }

    /// The row of table `t` whose object has the stable identifier `id`
    /// (see [`TableId::has_ids`]).
    pub fn by_id(&self, t: TableId, id: u32) -> Option<RowKey> {
        let m = self.model;
        let key = match t {
            TableId::Joints => RowKey::Joint(JointId(id)),
            TableId::Frames => RowKey::Frame(FrameId(id)),
            TableId::Areas => RowKey::Area(AreaId(id)),
            TableId::Openings => RowKey::Opening(OpeningId(id)),
            TableId::MemberSets => RowKey::MemberSet(MemberSetId(id)),
            TableId::Groups => RowKey::Group(GroupId(id)),
            TableId::Materials => RowKey::Material(MaterialId(id)),
            TableId::FrameSections => RowKey::Section(SectionId(id)),
            TableId::ShellSections => RowKey::Shell(ShellSectionId(id)),
            TableId::Patterns => RowKey::Pattern(PatternId(id)),
            TableId::LoadAreas => RowKey::LoadArea(LoadAreaId(id)),
            TableId::Cases => RowKey::Case(CaseId(id)),
            TableId::Combos => RowKey::Combo(ComboId(id)),
            TableId::Storeys => RowKey::Storey(StoreyId(id)),
            TableId::SectionCuts => RowKey::SectionCut(SectionCutId(id)),
            _ => return None,
        };
        get(m, key).is_some().then_some(key)
    }

    pub fn joint_or_err(&self, name: &str) -> Result<JointId, String> {
        self.joint(name)
            .ok_or_else(|| format!("there is no joint '{}'", name.trim()))
    }
}

// ---- objects ------------------------------------------------------------------

/// The table a row key belongs to.
pub fn table_of(key: RowKey) -> Option<TableId> {
    Some(match key {
        RowKey::Joint(_) => TableId::Joints,
        RowKey::Frame(_) => TableId::Frames,
        RowKey::Area(_) => TableId::Areas,
        RowKey::AreaEdge(..) => TableId::AreaEdges,
        RowKey::MemberSet(_) => TableId::MemberSets,
        RowKey::Opening(_) => TableId::Openings,
        RowKey::Group(_) => TableId::Groups,
        RowKey::Material(_) => TableId::Materials,
        RowKey::Section(_) => TableId::FrameSections,
        RowKey::Shell(_) => TableId::ShellSections,
        RowKey::Pattern(_) => TableId::Patterns,
        RowKey::JointLoad(_) => TableId::JointLoads,
        RowKey::FrameLoad(_) => TableId::FrameLoads,
        RowKey::AreaLoad(_) => TableId::AreaLoads,
        RowKey::LoadArea(_) => TableId::LoadAreas,
        RowKey::FreeLoad(_) => TableId::FreeLoads,
        RowKey::Case(_) => TableId::Cases,
        RowKey::Combo(_) => TableId::Combos,
        RowKey::Storey(_) => TableId::Storeys,
        RowKey::SectionCut(_) => TableId::SectionCuts,
        RowKey::Generated(_) => TableId::GeneratedLoads,
        RowKey::Result(_) => return None,
    })
}

pub fn get(m: &Model, key: RowKey) -> Option<Obj> {
    Some(match key {
        RowKey::Joint(id) => Obj::Joint(m.joints.get(id)?.clone()),
        RowKey::Frame(id) => Obj::Frame(m.frames.get(id)?.clone()),
        RowKey::Area(id) => Obj::Area(m.areas.get(id)?.clone()),
        RowKey::AreaEdge(a, i) => Obj::AreaEdge(a, *m.areas.get(a)?.edges.get(i as usize)?),
        RowKey::MemberSet(id) => Obj::MemberSet(m.member_sets.get(id)?.clone()),
        RowKey::Opening(id) => Obj::Opening(m.openings.get(id)?.clone()),
        RowKey::Group(id) => Obj::Group(m.groups.get(id)?.clone()),
        RowKey::Material(id) => Obj::Material(m.materials.get(id)?.clone()),
        RowKey::Section(id) => Obj::Section(m.sections.get(id)?.clone()),
        RowKey::Shell(id) => Obj::Shell(m.shell_sections.get(id)?.clone()),
        RowKey::Pattern(id) => Obj::Pattern(m.patterns.get(id)?.clone()),
        RowKey::JointLoad(k) => Obj::JointLoad(m.joint_loads.get(k)?.clone()),
        RowKey::FrameLoad(k) => Obj::FrameLoad(m.frame_loads.get(k)?.clone()),
        RowKey::AreaLoad(k) => Obj::AreaLoad(m.area_loads.get(k)?.clone()),
        RowKey::LoadArea(id) => Obj::LoadArea(m.load_areas.get(id)?.clone()),
        RowKey::FreeLoad(k) => Obj::FreeLoad(m.free_loads.get(k)?.clone()),
        RowKey::Case(id) => Obj::Case(m.cases.get(id)?.clone()),
        RowKey::Combo(id) => Obj::Combo(m.combos.get(id)?.clone()),
        RowKey::Storey(id) => Obj::Storey(m.storeys.get(id)?.clone()),
        RowKey::SectionCut(id) => Obj::SectionCut(m.section_cuts.get(id)?.clone()),
        RowKey::Generated(0) => Obj::Seismic(Box::new(m.seismic.clone()?)),
        RowKey::Generated(_) => Obj::Wind(Box::new(m.wind.clone()?)),
        RowKey::Result(_) => return None,
    })
}

/// The generator that owns the load of a row (floor load area, snow, wind,
/// seismic): such rows are read-only until disconnected.
pub fn row_owner(m: &Model, key: RowKey) -> Option<LoadOwner> {
    match key {
        RowKey::JointLoad(k) => m.joint_loads.get(k).and_then(|l| m.load_owner(l.pattern, l.generated)),
        RowKey::FrameLoad(k) => m.frame_loads.get(k).and_then(|l| m.load_owner(l.pattern, l.generated)),
        RowKey::AreaLoad(k) => m.area_loads.get(k).and_then(|l| m.pattern_owner(l.pattern)),
        _ => None,
    }
}

/// Writes an edited object back to its row.
pub fn put(m: &mut Model, key: RowKey, obj: Obj) {
    fn set<T>(slot: Option<&mut T>, v: T) {
        if let Some(s) = slot {
            *s = v;
        }
    }
    match (key, obj) {
        (RowKey::Joint(id), Obj::Joint(v)) => set(m.joints.get_mut(id), v),
        (RowKey::Frame(id), Obj::Frame(v)) => set(m.frames.get_mut(id), v),
        (RowKey::Area(id), Obj::Area(v)) => set(m.areas.get_mut(id), v),
        (RowKey::MemberSet(id), Obj::MemberSet(v)) => set(m.member_sets.get_mut(id), v),
        (RowKey::Opening(id), Obj::Opening(v)) => set(m.openings.get_mut(id), v),
        (RowKey::Group(id), Obj::Group(v)) => set(m.groups.get_mut(id), v),
        (RowKey::Material(id), Obj::Material(v)) => set(m.materials.get_mut(id), v),
        (RowKey::Section(id), Obj::Section(v)) => set(m.sections.get_mut(id), v),
        (RowKey::Shell(id), Obj::Shell(v)) => set(m.shell_sections.get_mut(id), v),
        (RowKey::Pattern(id), Obj::Pattern(v)) => set(m.patterns.get_mut(id), v),
        (RowKey::JointLoad(k), Obj::JointLoad(v)) => set(m.joint_loads.get_mut(k), v),
        (RowKey::FrameLoad(k), Obj::FrameLoad(v)) => match m.frame_load_entry_of(k) {
            // A load on a list of frames: every copy takes the edit, each on its own frame.
            Some(e) if e.members.len() > 1 => m.edit_frame_load_entry(&e, |l| *l = FrameLoad { frame: l.frame, ..v.clone() }),
            _ => set(m.frame_loads.get_mut(k), v),
        },
        (RowKey::AreaLoad(k), Obj::AreaLoad(v)) => set(m.area_loads.get_mut(k), v),
        (RowKey::LoadArea(id), Obj::LoadArea(v)) => set(m.load_areas.get_mut(id), v),
        (RowKey::FreeLoad(k), Obj::FreeLoad(v)) => set(m.free_loads.get_mut(k), v),
        (RowKey::Case(id), Obj::Case(v)) => set(m.cases.get_mut(id), v),
        (RowKey::Combo(id), Obj::Combo(v)) => set(m.combos.get_mut(id), v),
        (RowKey::Storey(id), Obj::Storey(v)) => set(m.storeys.get_mut(id), v),
        (RowKey::SectionCut(id), Obj::SectionCut(v)) => set(m.section_cuts.get_mut(id), v),
        _ => {}
    }
}

/// Adds a new object; returns its row key.
pub fn insert(m: &mut Model, obj: Obj) -> RowKey {
    match obj {
        Obj::Joint(v) => RowKey::Joint(m.joints.insert(v)),
        Obj::Frame(v) => RowKey::Frame(m.frames.insert(v)),
        Obj::Area(v) => RowKey::Area(m.areas.insert(v)),
        // Edge assignments are not added in the tables (`TableId::can_add`).
        Obj::AreaEdge(a, e) => {
            m.set_area_edge(a, e.joints, EdgeChange::Support(e.support));
            m.set_area_edge(a, e.joints, EdgeChange::Hinge(e.hinge));
            RowKey::AreaEdge(a, m.areas.get(a).map_or(0, |x| x.edges.len().saturating_sub(1)) as u32)
        }
        Obj::MemberSet(v) => RowKey::MemberSet(m.member_sets.insert(v)),
        Obj::Opening(v) => RowKey::Opening(m.openings.insert(v)),
        Obj::Group(v) => RowKey::Group(m.groups.insert(v)),
        Obj::Material(v) => RowKey::Material(m.materials.insert(v)),
        Obj::Section(v) => RowKey::Section(m.sections.insert(v)),
        Obj::Shell(v) => RowKey::Shell(m.shell_sections.insert(v)),
        Obj::Pattern(v) => RowKey::Pattern(m.patterns.insert(v)),
        Obj::JointLoad(v) => {
            m.joint_loads.push(v);
            RowKey::JointLoad(m.joint_loads.len() - 1)
        }
        Obj::FrameLoad(v) => {
            m.frame_loads.push(v);
            RowKey::FrameLoad(m.frame_loads.len() - 1)
        }
        Obj::AreaLoad(v) => {
            m.area_loads.push(v);
            RowKey::AreaLoad(m.area_loads.len() - 1)
        }
        Obj::LoadArea(v) => RowKey::LoadArea(m.load_areas.insert(v)),
        Obj::FreeLoad(v) => {
            m.free_loads.push(v);
            RowKey::FreeLoad(m.free_loads.len() - 1)
        }
        Obj::Case(v) => RowKey::Case(m.cases.insert(v)),
        Obj::Combo(v) => RowKey::Combo(m.combos.insert(v)),
        Obj::Storey(v) => RowKey::Storey(m.storeys.insert(v)),
        Obj::SectionCut(v) => RowKey::SectionCut(m.section_cuts.insert(v)),
        // Generated loads are not added in the tables (`TableId::can_add`).
        Obj::Seismic(_) => RowKey::Generated(0),
        Obj::Wind(_) => RowKey::Generated(1),
    }
}

/// The joint, frame or area a row is about.
pub fn obj_ref(key: RowKey, obj: &Obj) -> Option<ObjRef> {
    match (key, obj) {
        (RowKey::Joint(id), _) => Some(ObjRef::Joint(id)),
        (RowKey::AreaEdge(a, _), _) => Some(ObjRef::Area(a)),
        (RowKey::Frame(id), _) => Some(ObjRef::Frame(id)),
        (RowKey::Area(id), _) => Some(ObjRef::Area(id)),
        (RowKey::Opening(id), _) => Some(ObjRef::Opening(id)),
        (_, Obj::JointLoad(l)) => Some(ObjRef::Joint(l.joint)),
        (_, Obj::FrameLoad(l)) => Some(ObjRef::Frame(l.frame)),
        (_, Obj::AreaLoad(l)) => Some(ObjRef::Area(l.area)),
        _ => None,
    }
}

/// The name of an object (a load is named by pattern and object).
pub fn obj_name(m: &Model, obj: &Obj) -> String {
    match obj {
        Obj::Joint(v) => v.name.clone(),
        Obj::Frame(v) => v.name.clone(),
        Obj::Area(v) => v.name.clone(),
        Obj::Opening(v) => v.name.clone(),
        Obj::AreaEdge(a, e) => format!("{}/{}–{}", m.areas.name_of(*a), m.joints.name_of(e.joints[0]), m.joints.name_of(e.joints[1])),
        Obj::MemberSet(v) => v.name.clone(),
        Obj::Group(v) => v.name.clone(),
        Obj::Material(v) => v.name.clone(),
        Obj::Section(v) => v.name.clone(),
        Obj::Shell(v) => v.name.clone(),
        Obj::Pattern(v) => v.name.clone(),
        Obj::LoadArea(v) => v.name.clone(),
        Obj::Case(v) => v.name.clone(),
        Obj::Combo(v) => v.name.clone(),
        Obj::Storey(v) => v.name.clone(),
        Obj::SectionCut(v) => v.name.clone(),
        Obj::Seismic(_) => "Seismic loads".into(),
        Obj::Wind(_) => "Wind loads".into(),
        Obj::JointLoad(l) => format!(
            "{}/{}",
            m.patterns.name_of(l.pattern),
            m.joints.name_of(l.joint)
        ),
        Obj::FrameLoad(l) => format!(
            "{}/{}",
            m.patterns.name_of(l.pattern),
            m.frames.name_of(l.frame)
        ),
        Obj::FreeLoad(l) => format!("{}/{}", m.patterns.name_of(l.pattern), l.type_label().to_lowercase()),
        Obj::AreaLoad(l) => format!(
            "{}/{}",
            m.patterns.name_of(l.pattern),
            m.areas.name_of(l.area)
        ),
    }
}

/// Sets the name of a named object.
pub fn set_name(obj: &mut Obj, name: String) {
    match obj {
        Obj::Joint(v) => v.name = name,
        Obj::Frame(v) => v.name = name,
        Obj::Area(v) => v.name = name,
        Obj::Opening(v) => v.name = name,
        Obj::MemberSet(v) => v.name = name,
        Obj::Group(v) => v.name = name,
        Obj::Material(v) => v.name = name,
        Obj::Section(v) => v.name = name,
        Obj::Shell(v) => v.name = name,
        Obj::Pattern(v) => v.name = name,
        Obj::LoadArea(v) => v.name = name,
        Obj::Case(v) => v.name = name,
        Obj::Combo(v) => v.name = name,
        Obj::Storey(v) => v.name = name,
        Obj::SectionCut(v) => v.name = name,
        Obj::JointLoad(_) | Obj::FrameLoad(_) | Obj::AreaLoad(_) | Obj::FreeLoad(_) | Obj::Seismic(_) | Obj::Wind(_) | Obj::AreaEdge(..) => {}
    }
}

/// Gives a new object of a named table the name `name` (already checked).
pub fn rename_new(obj: &mut Obj, name: String) {
    set_name(obj, name);
}
