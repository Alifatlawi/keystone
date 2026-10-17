//! CPU-side geometry for the hardware view (no GPU calls).
//!
//! Frames are drawn as one *prototype* mesh per section, swept along a unit
//! length and placed by a 64-byte per-frame instance:
//! `world = origin + e1·t·L + e2·y + e3·z`, where `(y, z)` are the profile
//! coordinates (local axes 2 and 3, centroid at 0) and `t ∈ [0, 1]` runs from
//! joint i to joint j. Side walls are split into `segments` pieces along `t`
//! so the vertex shader can bend them with resampled deflections. Shell areas
//! use a single unit-slab prototype placed by [`AreaInstance`].
//!
//! Instance positions are stored relative to a scene origin (close to the
//! model) so they stay accurate in `f32`.

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Vec3};
use crate::ColorMode;
use keystone_core::{AreaId, FrameId, FrameSection, GroupId, JointId, MaterialId, Model, SectionId, SectionProfile, ShellSectionId};
use keystone_solver::{AnalysisMesh, FrameResult, MeshNodeId};
use keystone_solver::elements::frame::local_axes;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

/// Longitudinal subdivisions of every frame prototype (deflection samples − 1).
pub const FRAME_SEGMENTS: u32 = 8;

/// Corners closer than this to straight (in radians) get no longitudinal edge
/// line and are shaded smoothly: above the 15° steps of a rounded tube's
/// corner arcs (a quarter of `PROFILE_SEGMENTS`), far below a plate corner.
const CORNER_ANGLE: f64 = 0.3;

/// One vertex of a prototype mesh.
///
/// For frame prototypes `yz` is the profile point, `t` the position along the
/// member (0 at joint i, 1 at joint j) and `n_local` the normal in local axes
/// (1, 2, 3). For the slab prototype `yz` holds the bilinear corner weights
/// `(u, v)`, `t` the offset through the thickness in units of thickness (±½)
/// and `n_local` the normal in (u, v, w) slab coordinates.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct ProtoVertex {
    pub yz: [f32; 2],
    pub t: f32,
    pub n_local: [f32; 3],
}

/// Mesh shared by every instance of one section (or by all slabs).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prototype {
    pub vertices: Vec<ProtoVertex>,
    /// Triangle list, counter-clockwise seen from outside.
    pub indices: Vec<u32>,
    /// Line list: end outlines and longitudinal lines at sharp corners.
    pub edge_indices: Vec<u32>,
}

/// Per-frame instance data (64 bytes, matches the vertex-buffer layout).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct FrameInstance {
    /// Joint i relative to the scene origin.
    pub origin: [f32; 3],
    pub length: f32,
    pub e1: [f32; 3],
    /// `FrameId` value.
    pub object: u32,
    pub e2: [f32; 3],
    /// RGBA8, red in the low byte.
    pub color: u32,
    pub e3: [f32; 3],
    pub _pad: u32,
}

/// Per-area instance data (80 bytes). Triangles repeat their last corner.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct AreaInstance {
    /// Corners relative to the scene origin, in joint order.
    pub p: [[f32; 3]; 4],
    pub thickness: f32,
    /// RGBA8, red in the low byte.
    pub color: u32,
    /// `AreaId` value.
    pub object: u32,
    /// Index of each corner joint in [`SceneMeshes::joints`] (for deflections).
    pub joint_idx: [u32; 4],
    pub _pad: u32,
}

const _: () = assert!(std::mem::size_of::<FrameInstance>() == 64);
const _: () = assert!(std::mem::size_of::<AreaInstance>() == 80);
const _: () = assert!(std::mem::size_of::<ProtoVertex>() == 24);

impl FrameInstance {
    /// Instance for a member from `pi` to `pj` with the solver's local axes
    /// (including the section rotation `angle_deg`). `None` for zero length.
    pub fn new(object: FrameId, pi: DVec3, pj: DVec3, angle_deg: f64, origin: DVec3, color: u32) -> Option<Self> {
        let rot = local_axes(pi.to_array(), pj.to_array(), angle_deg)?;
        let row = |k: usize| Vec3::new(rot[(k, 0)] as f32, rot[(k, 1)] as f32, rot[(k, 2)] as f32).to_array();
        Some(Self {
            origin: (pi - origin).as_vec3().to_array(),
            length: (pj - pi).length() as f32,
            e1: row(0),
            object: object.0,
            e2: row(1),
            color,
            e3: row(2),
            _pad: 0,
        })
    }

    /// Origin-relative position of a prototype vertex (mirror of the vertex shader).
    pub fn place(&self, v: &ProtoVertex) -> Vec3 {
        Vec3::from(self.origin)
            + Vec3::from(self.e1) * (v.t * self.length)
            + Vec3::from(self.e2) * v.yz[0]
            + Vec3::from(self.e3) * v.yz[1]
    }

    /// Normal of a prototype vertex in world axes.
    pub fn normal(&self, v: &ProtoVertex) -> Vec3 {
        let n = v.n_local;
        (Vec3::from(self.e1) * n[0] + Vec3::from(self.e2) * n[1] + Vec3::from(self.e3) * n[2]).normalize_or_zero()
    }
}

impl AreaInstance {
    fn corner(&self, k: usize) -> Vec3 {
        Vec3::from(self.p[k])
    }

    /// Unit normal from the corner diagonals (the shell local-axis-3 formula).
    pub fn normal(&self) -> Vec3 {
        let (p0, p1, p2, p3) = (self.corner(0), self.corner(1), self.corner(2), self.corner(3));
        let n = if p3 == p2 { (p1 - p0).cross(p2 - p0) } else { (p2 - p0).cross(p3 - p1) };
        n.normalize_or_zero()
    }

    /// Origin-relative position of a slab-prototype vertex (mirror of the vertex shader).
    pub fn place(&self, v: &ProtoVertex) -> Vec3 {
        let (u, w) = (v.yz[0], v.yz[1]);
        let mid = self.corner(0) * ((1.0 - u) * (1.0 - w))
            + self.corner(1) * (u * (1.0 - w))
            + self.corner(2) * (u * w)
            + self.corner(3) * ((1.0 - u) * w);
        mid + self.normal() * (v.t * self.thickness)
    }
}

/// Packs an opaque colour as RGBA8 with red in the low byte.
pub fn pack_rgba(r: u8, g: u8, b: u8, a: u8) -> u32 {
    u32::from_le_bytes([r, g, b, a])
}

const PALETTE: [[u8; 3]; 8] = [
    [196, 160, 92],
    [110, 160, 210],
    [150, 190, 120],
    [205, 125, 110],
    [170, 140, 200],
    [120, 190, 185],
    [215, 185, 120],
    [160, 160, 170],
];

/// Default colour of a frame section.
pub fn section_color(id: SectionId) -> u32 {
    let [r, g, b] = PALETTE[id.0 as usize % PALETTE.len()];
    pack_rgba(r, g, b, 255)
}

/// Default colour of a shell section.
pub fn shell_color(id: ShellSectionId) -> u32 {
    let [r, g, b] = PALETTE[(id.0 as usize + 3) % PALETTE.len()];
    pack_rgba(r, g, b, 255)
}

/// Colour of a material (shared by its frames and areas).
pub fn material_color(id: MaterialId) -> u32 {
    let [r, g, b] = PALETTE[(id.0 as usize + 1) % PALETTE.len()];
    pack_rgba(r, g, b, 255)
}

/// Structural role of a frame or area, from its orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectType {
    Column,
    Beam,
    Brace,
    Slab,
    Wall,
}

impl ObjectType {
    pub const ALL: [ObjectType; 5] = [Self::Column, Self::Beam, Self::Brace, Self::Slab, Self::Wall];

    pub fn label(self) -> &'static str {
        match self {
            Self::Column => "Columns",
            Self::Beam => "Beams",
            Self::Brace => "Braces",
            Self::Slab => "Slabs",
            Self::Wall => "Walls",
        }
    }

    pub fn color(self) -> u32 {
        let [r, g, b] = match self {
            Self::Column => [205, 125, 110],
            Self::Beam => [110, 160, 210],
            Self::Brace => [150, 190, 120],
            Self::Slab => [196, 175, 120],
            Self::Wall => [170, 140, 200],
        };
        pack_rgba(r, g, b, 255)
    }

    /// Vertical members are columns, members within 10 degrees of horizontal beams.
    pub fn of_frame(a: [f64; 3], b: [f64; 3]) -> Self {
        let d = DVec3::from_array(b) - DVec3::from_array(a);
        let len = d.length();
        if len <= 0.0 {
            return Self::Beam;
        }
        let rise = d.z.abs() / len;
        if rise >= 0.985 {
            Self::Column
        } else if rise <= 0.174 {
            Self::Beam
        } else {
            Self::Brace
        }
    }

    /// Areas facing up or down are slabs, the others walls.
    pub fn of_area(points: &[[f64; 3]]) -> Self {
        if points.len() < 3 {
            return Self::Slab;
        }
        let p = |k: usize| DVec3::from_array(points[k]);
        let n = if points.len() >= 4 { (p(2) - p(0)).cross(p(3) - p(1)) } else { (p(1) - p(0)).cross(p(2) - p(0)) };
        if n.length() > 0.0 && (n.z / n.length()).abs() < 0.5 { Self::Wall } else { Self::Slab }
    }
}

/// Colour of frame `id` in `mode` (`None` for a frame with missing data).
pub fn frame_color(model: &Model, id: FrameId, mode: ColorMode) -> Option<u32> {
    let f = model.frames.get(id)?;
    Some(match mode {
        ColorMode::Section => section_color(f.section),
        ColorMode::Material => material_color(model.sections.get(f.section)?.material),
        ColorMode::ObjectType => {
            let (a, b) = (model.joints.get(f.joint_i)?.position, model.joints.get(f.joint_j)?.position);
            ObjectType::of_frame(a, b).color()
        }
        ColorMode::Group => group_of(model, keystone_core::groups::ObjectRef::Frame(id), None).map_or(UNGROUPED, |g| group_color(model, g)),
    })
}

/// Colour of area `id` in `mode` (`None` for an area with missing data).
pub fn area_color(model: &Model, id: AreaId, mode: ColorMode) -> Option<u32> {
    let a = model.areas.get(id)?;
    Some(match mode {
        ColorMode::Section => shell_color(a.section),
        ColorMode::Material => material_color(model.shell_sections.get(a.section)?.material),
        ColorMode::ObjectType => {
            let pts = a.joints.iter().map(|&j| model.joints.get(j).map(|j| j.position)).collect::<Option<Vec<_>>>()?;
            ObjectType::of_area(&pts).color()
        }
        ColorMode::Group => group_of(model, keystone_core::groups::ObjectRef::Area(id), None).map_or(UNGROUPED, |g| group_color(model, g)),
    })
}

// ---- colour by group ----------------------------------------------------------

/// Colour of the objects in no (shown) group when colouring by group.
pub const UNGROUPED: u32 = u32::from_le_bytes([150, 152, 158, 255]);

/// The display colour of group `g` (packed; grey for a missing group).
pub fn group_color(model: &Model, g: GroupId) -> u32 {
    model.groups.get(g).map_or(UNGROUPED, |g| pack_rgba(g.color[0], g.color[1], g.color[2], 255))
}

/// The group an object is coloured by: the first group of the model's list
/// (among `shown`, when given) that holds it; a frame also through a member
/// set the group holds.
pub fn group_of(model: &Model, o: keystone_core::groups::ObjectRef, shown: Option<&BTreeSet<GroupId>>) -> Option<GroupId> {
    use keystone_core::groups::ObjectRef as O;
    model.groups.iter().filter(|(id, _)| shown.is_none_or(|s| s.contains(id))).find_map(|(id, g)| {
        let hit = g.objects.contains(o)
            || match o {
                O::Frame(f) => g.objects.member_sets.iter().any(|&s| model.member_sets.get(s).is_some_and(|ms| ms.frames.contains(&f))),
                _ => false,
            };
        hit.then_some(id)
    })
}

/// Frame and area colours of "colour by group" (see [`group_of`]): objects
/// in no shown group are [`UNGROUPED`]. `key` identifies the colours (the
/// model revision and the shown groups).
pub fn group_override(model: &Model, shown: Option<&BTreeSet<GroupId>>, key: u64) -> ColorOverride {
    let mut frames = HashMap::new();
    let mut areas = HashMap::new();
    let mut joints = HashMap::new();
    for (_, g) in model.groups.iter().filter(|(id, _)| shown.is_none_or(|s| s.contains(id))) {
        let c = pack_rgba(g.color[0], g.color[1], g.color[2], 255);
        for f in g.objects.frames_with_sets(model) {
            frames.entry(f).or_insert(c);
        }
        for &a in g.objects.areas.iter().filter(|&&a| model.areas.contains(a)) {
            areas.entry(a).or_insert(c);
        }
        for &j in g.objects.joints.iter().filter(|&&j| model.joints.contains(j)) {
            joints.entry(j).or_insert(c);
        }
    }
    ColorOverride { key, frames, other: UNGROUPED, areas, other_area: Some(UNGROUPED), joints, other_joint: Some(UNGROUPED) }
}

/// Per-object colours replacing the colour mode (design ratios, colour by group).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ColorOverride {
    /// Changes whenever the colours change.
    pub key: u64,
    pub frames: HashMap<FrameId, u32>,
    /// Colour of the frames not in `frames`.
    pub other: u32,
    pub areas: HashMap<AreaId, u32>,
    /// Colour of the areas not in `areas` (`None`: their colour-mode colour).
    pub other_area: Option<u32>,
    /// Joint colours (joints are drawn by the front ends, not the scene).
    pub joints: HashMap<JointId, u32>,
    /// Colour of the joints not in `joints` (`None`: the usual joint colour).
    pub other_joint: Option<u32>,
}

impl ColorOverride {
    /// The overriding colour of joint `id`, if any.
    pub fn joint(&self, id: JointId) -> Option<u32> {
        self.joints.get(&id).copied().or(self.other_joint)
    }

    /// The overriding colour of area `id`, if any.
    pub fn area(&self, id: AreaId) -> Option<u32> {
        self.areas.get(&id).copied().or(self.other_area)
    }
}

/// Which classes the scene contains and how they are coloured (objects hidden
/// in a window are flagged per instance instead; see `views::Visibility`).
#[derive(Debug, Clone, PartialEq)]
pub struct SceneStyle {
    pub colors: ColorMode,
    pub frames: bool,
    pub areas: bool,
    /// Frame (and area) colours overriding `colors`.
    pub frame_colors: Option<std::sync::Arc<ColorOverride>>,
}

impl Default for SceneStyle {
    fn default() -> Self {
        Self { colors: ColorMode::Section, frames: true, areas: true, frame_colors: None }
    }
}

impl SceneStyle {
    /// Changes whenever the style changes (the scene is rebuilt).
    pub fn key(&self) -> u64 {
        let mode = match self.colors {
            ColorMode::Section => 0,
            ColorMode::Material => 1,
            ColorMode::ObjectType => 2,
            ColorMode::Group => 3,
        };
        let base = mode | (self.frames as u64) << 2 | (self.areas as u64) << 3;
        match &self.frame_colors {
            None => base,
            Some(o) => base | 1 << 4 | o.key << 5,
        }
    }

    /// The override in effect: the given one, or the groups' colours when
    /// colouring by group without one.
    fn resolved(&self, model: &Model) -> Option<std::borrow::Cow<'_, ColorOverride>> {
        match (&self.frame_colors, self.colors) {
            (Some(o), _) => Some(std::borrow::Cow::Borrowed(o.as_ref())),
            (None, ColorMode::Group) => Some(std::borrow::Cow::Owned(group_override(model, None, 0))),
            _ => None,
        }
    }

    fn frame_color(&self, model: &Model, over: Option<&ColorOverride>, id: FrameId, section: SectionId) -> u32 {
        match over {
            Some(o) => o.frames.get(&id).copied().unwrap_or(o.other),
            None => frame_color(model, id, self.colors).unwrap_or_else(|| section_color(section)),
        }
    }

    fn area_color(&self, model: &Model, over: Option<&ColorOverride>, id: AreaId, section: ShellSectionId) -> u32 {
        over.and_then(|o| o.area(id)).or_else(|| area_color(model, id, self.colors)).unwrap_or_else(|| shell_color(section))
    }
}

// ---- prototypes -------------------------------------------------------------

fn vertex(p: [f64; 2], t: f64, n: [f64; 3]) -> ProtoVertex {
    ProtoVertex { yz: [p[0] as f32, p[1] as f32], t: t as f32, n_local: [n[0] as f32, n[1] as f32, n[2] as f32] }
}

/// Outward normal `[n2, n3]` of the loop edge from `a` to `b`: to the right of
/// the edge, which is outside the material for a counter-clockwise outer loop
/// and for clockwise holes alike.
fn edge_normal(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    let (dy, dz) = (b[0] - a[0], b[1] - a[1]);
    let len = dy.hypot(dz);
    if len > 0.0 { [dz / len, -dy / len] } else { [0.0, 0.0] }
}

/// Swept mesh of a section profile along `t ∈ [0, 1]` with `segments`
/// longitudinal subdivisions.
pub fn section_prototype(profile: &SectionProfile, segments: u32) -> Prototype {
    let segs = segments.max(1);
    let stations: Vec<(f64, &SectionProfile)> = (0..=segs).map(|s| (s as f64 / segs as f64, profile)).collect();
    swept_prototype(&stations)
}

/// Swept mesh through profiles at stations `t` (increasing from 0 to 1),
/// all with the same loops and points (a tapered section: each point moves
/// in a straight line between stations).
pub fn swept_prototype(stations: &[(f64, &SectionProfile)]) -> Prototype {
    let nst = stations.len() as u32;
    let segs = nst - 1;
    let first = stations[0].1;
    let mut out = Prototype::default();
    let loop_ids: Vec<usize> = (0..first.loops.len()).filter(|&l| first.loops[l].len() >= 3).collect();
    let pts_at = |s: usize, l: usize| -> &Vec<[f64; 2]> { &stations[s].1.loops[l] };

    for &l in &loop_ids {
        let n = first.loops[l].len();
        let normals: Vec<Vec<[f64; 2]>> = (0..nst as usize)
            .map(|s| {
                let pts = pts_at(s, l);
                (0..n).map(|i| edge_normal(pts[i], pts[(i + 1) % n])).collect()
            })
            .collect();
        let base = out.vertices.len() as u32;
        let mut quad = |a0: u32, b0: u32, a1: u32, b1: u32| out.indices.extend_from_slice(&[a0, b0, b1, a0, b1, a1]);
        if first.smooth {
            // One vertex per profile point and station, normals averaged.
            let idx = |i: usize, s: u32| base + i as u32 * nst + s;
            for i in 0..n {
                for s in 0..nst as usize {
                    let (na, nb) = (normals[s][(i + n - 1) % n], normals[s][i]);
                    let (sy, sz) = (na[0] + nb[0], na[1] + nb[1]);
                    let len = sy.hypot(sz).max(1e-300);
                    out.vertices.push(vertex(pts_at(s, l)[i], stations[s].0, [0.0, sy / len, sz / len]));
                }
            }
            for i in 0..n {
                let j = (i + 1) % n;
                for s in 0..segs {
                    quad(idx(i, s), idx(j, s), idx(i, s + 1), idx(j, s + 1));
                }
            }
        } else {
            // Two vertices per edge and station so every wall has a flat
            // normal; at a point where the outline turns by no more than
            // CORNER_ANGLE (the arcs of a rounded tube) both sides share the
            // averaged normal so the curve shades smoothly.
            let idx = |i: usize, s: u32, end: u32| base + (i as u32 * nst + s) * 2 + end;
            let point_normal = |s: usize, k: usize, edge: usize| -> [f64; 3] {
                let (na, nb) = (normals[s][(k + n - 1) % n], normals[s][k]);
                let cos = (na[0] * nb[0] + na[1] * nb[1]).clamp(-1.0, 1.0);
                if cos.acos() > CORNER_ANGLE {
                    [0.0, normals[s][edge][0], normals[s][edge][1]]
                } else {
                    let (sy, sz) = (na[0] + nb[0], na[1] + nb[1]);
                    let len = sy.hypot(sz).max(1e-300);
                    [0.0, sy / len, sz / len]
                }
            };
            for i in 0..n {
                let j = (i + 1) % n;
                for s in 0..nst as usize {
                    let pts = pts_at(s, l);
                    out.vertices.push(vertex(pts[i], stations[s].0, point_normal(s, i, i)));
                    out.vertices.push(vertex(pts[j], stations[s].0, point_normal(s, j, i)));
                }
            }
            for i in 0..n {
                for s in 0..segs {
                    quad(idx(i, s, 0), idx(i, s, 1), idx(i, s + 1, 0), idx(i, s + 1, 1));
                }
            }
            for i in 0..n {
                let (na, nb) = (normals[0][(i + n - 1) % n], normals[0][i]);
                let cos = (na[0] * nb[0] + na[1] * nb[1]).clamp(-1.0, 1.0);
                if cos.acos() > CORNER_ANGLE {
                    for s in 0..segs {
                        out.edge_indices.extend_from_slice(&[idx(i, s, 0), idx(i, s + 1, 0)]);
                    }
                }
            }
        }
    }

    // End caps: t = 0 faces −1, t = 1 faces +1.
    for (s, n1) in [(0usize, -1.0), (nst as usize - 1, 1.0)] {
        let owned: Vec<Vec<[f64; 2]>> = loop_ids.iter().map(|&l| pts_at(s, l).clone()).collect();
        // Every counter-clockwise loop starts a region of its own (a double
        // angle has two); clockwise loops are holes of the region before them.
        let mut triangles: Vec<[u32; 3]> = Vec::new();
        let mut k = 0;
        let mut offset = 0u32;
        while k < owned.len() {
            let mut end = k + 1;
            while end < owned.len() && SectionProfile::loop_area(&owned[end]) < 0.0 {
                end += 1;
            }
            triangles.extend(triangulate(&owned[k..end]).into_iter().map(|t| t.map(|i| i + offset)));
            offset += owned[k..end].iter().map(|l| l.len() as u32).sum::<u32>();
            k = end;
        }
        let t = stations[s].0;
        let base = out.vertices.len() as u32;
        for p in owned.iter().flatten() {
            out.vertices.push(vertex(*p, t, [n1, 0.0, 0.0]));
        }
        for &[a, b, c] in &triangles {
            if n1 > 0.0 {
                out.indices.extend_from_slice(&[base + a, base + b, base + c]);
            } else {
                out.indices.extend_from_slice(&[base + a, base + c, base + b]);
            }
        }
        let mut offset = base;
        for l in &owned {
            let n = l.len() as u32;
            for i in 0..n {
                out.edge_indices.extend_from_slice(&[offset + i, offset + (i + 1) % n]);
            }
            offset += n;
        }
    }
    out
}

/// Profiles along a tapered section on a frame of length `length` with end
/// offsets `offsets` (the taper runs along the clear length, as in the
/// analysis): stations at the [`FRAME_SEGMENTS`] even divisions, the offset
/// ends and the segment ends (where the outline kinks or steps; a step gets
/// two stations a hair apart). When the shapes along it do not share one
/// outline topology (different kinds, a root radius appearing), the start
/// profile is scaled to each station's depth and width instead.
pub fn tapered_profiles(section: &FrameSection, length: f64, offsets: (f64, f64)) -> Vec<(f64, SectionProfile)> {
    let clear = (length - offsets.0 - offsets.1).max(0.0);
    let Some(layout) = section.layout(clear) else {
        let p = section.shape.profile();
        return vec![(0.0, p.clone()), (1.0, p)];
    };
    let mut ts: Vec<f64> = (0..=FRAME_SEGMENTS).map(|s| s as f64 / FRAME_SEGMENTS as f64).collect();
    let to_t = |x: f64| if length > 0.0 { ((offsets.0 + x) / length).clamp(0.0, 1.0) } else { 0.0 };
    ts.extend([to_t(0.0), to_t(clear)]);
    let eps = 1e-4;
    for b in layout.breaks() {
        let t = to_t(b);
        ts.extend([t - eps, t, t + eps].into_iter().filter(|t| (0.0..=1.0).contains(t)));
    }
    ts.sort_by(f64::total_cmp);
    ts.dedup_by(|a, b| (*a - *b).abs() < 0.25 * eps);
    // A shape just before each station on a step, the later one at it.
    let shape_at = |t: f64| layout.shape_at(t * length - offsets.0).unwrap_or_else(|| section.shape.clone());
    let profiles: Vec<SectionProfile> = ts.iter().map(|&t| shape_at(t).profile()).collect();
    let same_topology = profiles.iter().all(|p| {
        p.loops.len() == profiles[0].loops.len() && p.loops.iter().zip(&profiles[0].loops).all(|(a, b)| a.len() == b.len())
    });
    if same_topology {
        return ts.into_iter().zip(profiles).collect();
    }
    let base = section.shape.profile();
    let (lo, hi) = base.bounds();
    let (d0, w0) = ((hi[0] - lo[0]).max(1e-9), (hi[1] - lo[1]).max(1e-9));
    ts.into_iter()
        .map(|t| {
            let (d, w) = layout.outline_at(t * length - offsets.0);
            let (sy, sz) = (d / d0, w / w0);
            let mut p = base.clone();
            for l in &mut p.loops {
                for q in l.iter_mut() {
                    *q = [q[0] * sy, q[1] * sz];
                }
            }
            (t, p)
        })
        .collect()
}

/// Unit slab: the bilinear patch `(u, v) ∈ [0, 1]²` swept through `w ∈ [−½, ½]`.
pub fn slab_prototype() -> Prototype {
    let corners = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let mut out = Prototype::default();
    for (w, nw) in [(-0.5, -1.0), (0.5, 1.0)] {
        let base = out.vertices.len() as u32;
        for c in corners {
            out.vertices.push(vertex(c, w, [0.0, 0.0, nw]));
        }
        if nw > 0.0 {
            out.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        } else {
            out.indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
        }
        for i in 0..4 {
            out.edge_indices.extend_from_slice(&[base + i, base + (i + 1) % 4]);
        }
    }
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let n = edge_normal(a, b);
        let base = out.vertices.len() as u32;
        for (p, w) in [(a, -0.5), (b, -0.5), (a, 0.5), (b, 0.5)] {
            out.vertices.push(vertex(p, w, [n[0], n[1], 0.0]));
        }
        // Edge a→b runs counter-clockwise, so the outside is to its right.
        out.indices.extend_from_slice(&[base, base + 1, base + 3, base, base + 3, base + 2]);
        out.edge_indices.extend_from_slice(&[base, base + 2]);
    }
    out
}

// ---- polygon triangulation ----------------------------------------------------

fn cross(o: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

fn inside_triangle(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    cross(a, b, p) >= 0.0 && cross(b, c, p) >= 0.0 && cross(c, a, p) >= 0.0
}

/// True when the closed segments `p1q1` and `p2q2` touch or cross.
fn segments_meet(p1: [f64; 2], q1: [f64; 2], p2: [f64; 2], q2: [f64; 2]) -> bool {
    let on = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        r[0] >= p[0].min(q[0]) && r[0] <= p[0].max(q[0]) && r[1] >= p[1].min(q[1]) && r[1] <= p[1].max(q[1])
    };
    let (d1, d2, d3, d4) = (cross(p2, q2, p1), cross(p2, q2, q1), cross(p1, q1, p2), cross(p1, q1, q2));
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0)) && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0)) {
        return true;
    }
    (d1 == 0.0 && on(p2, q2, p1))
        || (d2 == 0.0 && on(p2, q2, q1))
        || (d3 == 0.0 && on(p1, q1, p2))
        || (d4 == 0.0 && on(p1, q1, q2))
}

/// Triangulates a counter-clockwise outer loop with clockwise holes. Returns
/// counter-clockwise triangles indexing the loops' points concatenated in order.
pub fn triangulate(loops: &[Vec<[f64; 2]>]) -> Vec<[u32; 3]> {
    let Some(outer) = loops.first().filter(|l| l.len() >= 3) else { return Vec::new() };
    let pts: Vec<[f64; 2]> = loops.iter().flatten().copied().collect();
    let mut offsets = Vec::with_capacity(loops.len());
    let mut acc = 0u32;
    for l in loops {
        offsets.push(acc);
        acc += l.len() as u32;
    }
    let mut poly: Vec<u32> = (0..outer.len() as u32).collect();
    let mut holes: Vec<Vec<u32>> = loops
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, l)| l.len() >= 3)
        .map(|(k, l)| (offsets[k]..offsets[k] + l.len() as u32).collect())
        .collect();
    // Bridge holes in from the one reaching furthest along +y.
    holes.sort_by(|a, b| {
        let m = |h: &Vec<u32>| h.iter().map(|&i| pts[i as usize][0]).fold(f64::NEG_INFINITY, f64::max);
        m(b).total_cmp(&m(a))
    });
    while !holes.is_empty() {
        let hole = holes.remove(0);
        poly = bridge(&pts, &poly, &hole, &holes);
    }
    ear_clip(&pts, poly)
}

/// Joins `hole` into `poly` through the shortest diagonal that crosses no edge.
fn bridge(pts: &[[f64; 2]], poly: &[u32], hole: &[u32], others: &[Vec<u32>]) -> Vec<u32> {
    let p = |i: u32| pts[i as usize];
    let edges = || {
        let ring = |r: &[u32]| (0..r.len()).map(|k| (r[k], r[(k + 1) % r.len()])).collect::<Vec<_>>();
        let mut e = ring(poly);
        e.extend(ring(hole));
        for o in others {
            e.extend(ring(o));
        }
        e
    };
    let all_edges = edges();
    let n = poly.len();
    let mut candidates: Vec<(f64, usize, usize)> = Vec::new();
    for (a, &oi) in poly.iter().enumerate() {
        for (b, &hi) in hole.iter().enumerate() {
            let (o, h) = (p(oi), p(hi));
            candidates.push(((o[0] - h[0]).hypot(o[1] - h[1]), a, b));
        }
    }
    candidates.sort_by(|x, y| x.0.total_cmp(&y.0));
    let visible = |a: usize, b: usize| {
        let (o, h) = (p(poly[a]), p(hole[b]));
        // The diagonal must leave `o` into the polygon's interior wedge.
        let (prev, next) = (p(poly[(a + n - 1) % n]), p(poly[(a + 1) % n]));
        let to_next = [next[0] - o[0], next[1] - o[1]];
        let to_prev = [prev[0] - o[0], prev[1] - o[1]];
        let d = [h[0] - o[0], h[1] - o[1]];
        let c = |u: [f64; 2], v: [f64; 2]| u[0] * v[1] - u[1] * v[0];
        let inside = if cross(prev, o, next) > 0.0 {
            c(to_next, d) > 0.0 && c(d, to_prev) > 0.0
        } else {
            !(c(to_prev, d) >= 0.0 && c(d, to_next) >= 0.0)
        };
        inside
            && all_edges.iter().all(|&(u, v)| {
                let (pu, pv) = (p(u), p(v));
                let shares = [pu, pv].iter().any(|&q| q == o || q == h);
                shares || !segments_meet(o, h, pu, pv)
            })
    };
    let (a, b) = candidates.iter().find(|&&(_, a, b)| visible(a, b)).map(|&(_, a, b)| (a, b)).unwrap_or((0, 0));
    let mut out = Vec::with_capacity(poly.len() + hole.len() + 2);
    out.extend_from_slice(&poly[..=a]);
    for k in 0..=hole.len() {
        out.push(hole[(b + k) % hole.len()]);
    }
    out.push(poly[a]);
    out.extend_from_slice(&poly[a + 1..]);
    out
}

fn ear_clip(pts: &[[f64; 2]], mut poly: Vec<u32>) -> Vec<[u32; 3]> {
    let p = |i: u32| pts[i as usize];
    let mut out = Vec::new();
    while poly.len() > 3 {
        let n = poly.len();
        let corner = |i: usize| (poly[(i + n - 1) % n], poly[i], poly[(i + 1) % n]);
        let is_ear = |i: usize| {
            let (a, b, c) = corner(i);
            let (pa, pb, pc) = (p(a), p(b), p(c));
            cross(pa, pb, pc) > 0.0
                && poly.iter().all(|&k| {
                    let q = p(k);
                    q == pa || q == pb || q == pc || !inside_triangle(q, pa, pb, pc)
                })
        };
        let pick = (0..n).find(|&i| is_ear(i)).or_else(|| {
            // Degenerate input: drop a collinear point, else clip the most convex corner.
            (0..n).find(|&i| {
                let (a, b, c) = corner(i);
                cross(p(a), p(b), p(c)) == 0.0
            })
        });
        let pick = pick.or_else(|| {
            (0..n)
                .map(|i| {
                    let (a, b, c) = corner(i);
                    (cross(p(a), p(b), p(c)), i)
                })
                .filter(|&(c, _)| c > 0.0)
                .max_by(|x, y| x.0.total_cmp(&y.0))
                .map(|(_, i)| i)
        });
        let Some(i) = pick else { break };
        let (a, b, c) = corner(i);
        if cross(p(a), p(b), p(c)) > 0.0 {
            out.push([a, b, c]);
        }
        poly.remove(i);
    }
    if poly.len() == 3 && cross(p(poly[0]), p(poly[1]), p(poly[2])) > 0.0 {
        out.push([poly[0], poly[1], poly[2]]);
    }
    out
}

// ---- scene ---------------------------------------------------------------------

/// All instances of one section, drawn with one instanced call.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionBatch {
    pub section: SectionId,
    pub prototype: Prototype,
    /// Range in [`SceneMeshes::frame_instances`].
    pub instances: Range<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SceneMeshes {
    pub origin: DVec3,
    /// One batch per section in use, in section order (a tapered section:
    /// one per frame length and end offsets).
    pub batches: Vec<SectionBatch>,
    /// Frame instances sorted by section (then frame id). A curved frame
    /// has one instance per straight segment.
    pub frame_instances: Vec<FrameInstance>,
    /// Per frame instance: where it starts along its frame object (0 except
    /// for the segments of curved frames).
    pub frame_starts: Vec<f64>,
    pub slab: Prototype,
    pub area_instances: Vec<AreaInstance>,
    /// Joint order used by [`AreaInstance::joint_idx`]; indices past its end
    /// are generated mesh joints (see `generated`).
    pub joints: Vec<JointId>,
    /// Per area instance: the analysis mesh element it draws, or `NO_ELEMENT`
    /// for an area drawn as one piece.
    pub area_elements: Vec<u32>,
    /// Generated mesh joint k (index `joints.len() + k`): an area and the
    /// index of the joint among that area's mesh nodes, where its results are.
    pub generated: Vec<(AreaId, u32)>,
}

/// [`SceneMeshes::area_elements`] of an area drawn as one piece.
pub const NO_ELEMENT: u32 = u32::MAX;

/// Builds the instanced meshes of a model with positions relative to `origin`.
/// Frames or areas with missing joints/sections or degenerate geometry are skipped.
pub fn build_scene(model: &Model, origin: DVec3) -> SceneMeshes {
    build_scene_styled(model, origin, &SceneStyle::default())
}

/// [`build_scene`] leaving out switched-off classes and colouring by `style.colors`.
pub fn build_scene_styled(model: &Model, origin: DVec3, style: &SceneStyle) -> SceneMeshes {
    build_scene_meshed(model, origin, style, None)
}

/// [`build_scene_styled`] drawing the areas of `mesh` as their analysis mesh
/// elements (so deflections and contours follow the mesh).
pub fn build_scene_meshed(model: &Model, origin: DVec3, style: &SceneStyle, mesh: Option<&AnalysisMesh>) -> SceneMeshes {
    let over = style.resolved(model);
    let over = over.as_deref();
    let pos = |j: JointId| model.joints.get(j).map(|jt| DVec3::from_array(jt.position));
    // A tapered section's drawing depends on the frame's length and end
    // offsets (absolute segments, the clear length): one batch per
    // combination (lengths to 0.1 mm), after the section's own place.
    // (instance, where it starts along its object) per batch key.
    type Batched = BTreeMap<(SectionId, Option<[i64; 3]>), Vec<(FrameInstance, f64)>>;
    let mut by_section: Batched = BTreeMap::new();
    for (id, f) in model.frames.iter() {
        if model.sections.get(f.section).is_none() || !style.frames {
            continue;
        }
        let (Some(pi), Some(pj)) = (pos(f.joint_i), pos(f.joint_j)) else { continue };
        let color = style.frame_color(model, over, id, f.section);
        // A curved frame: one instance per straight segment, local axes
        // carried along the arc (as analysed); drawn on its axis.
        if f.curve.is_some() && model.frame_is_curved(id) {
            let mut start = 0.0;
            for (a, b, angle) in model.frame_segments(id) {
                let (a, b) = (DVec3::from_array(a), DVec3::from_array(b));
                if let Some(inst) = FrameInstance::new(id, a, b, angle, origin, color) {
                    by_section.entry((f.section, None)).or_default().push((inst, start));
                }
                start += (b - a).length();
            }
            continue;
        }
        // The section at its true position (insertion point, joint offsets)
        // and orientation (advanced local axes).
        let (pi, pj, angle) = if f.insertion.is_eccentric() || f.axes_reference.is_some() {
            let (a, b, angle) = model.frame_drawn_line(id);
            (DVec3::from_array(a), DVec3::from_array(b), angle)
        } else {
            (pi, pj, f.angle)
        };
        if let Some(inst) = FrameInstance::new(id, pi, pj, angle, origin, color) {
            let key = model.sections[f.section].is_tapered().then(|| {
                let q = |v: f64| (v * 1.0e4).round() as i64;
                [q(model.frame_length(id)), q(f.offsets.i.max(0.0)), q(f.offsets.j.max(0.0))]
            });
            by_section.entry((f.section, key)).or_default().push((inst, 0.0));
        }
    }
    let mut batches = Vec::with_capacity(by_section.len());
    let mut frame_instances = Vec::new();
    let mut frame_starts = Vec::new();
    for ((section, key), insts) in by_section {
        let start = frame_instances.len() as u32;
        for (inst, s) in insts {
            frame_instances.push(inst);
            frame_starts.push(s);
        }
        let prototype = match key {
            None => section_prototype(&model.sections[section].shape.profile(), FRAME_SEGMENTS),
            Some([l, oi, oj]) => {
                let profiles = tapered_profiles(&model.sections[section], l as f64 * 1e-4, (oi as f64 * 1e-4, oj as f64 * 1e-4));
                let refs: Vec<(f64, &SectionProfile)> = profiles.iter().map(|(t, p)| (*t, p)).collect();
                swept_prototype(&refs)
            }
        };
        batches.push(SectionBatch { section, prototype, instances: start..frame_instances.len() as u32 });
    }

    let joints: Vec<JointId> = model.joints.ids().collect();
    let joint_index: BTreeMap<JointId, u32> = joints.iter().enumerate().map(|(k, &j)| (j, k as u32)).collect();
    let mut area_instances = Vec::new();
    let mut area_elements = Vec::new();
    let mut generated: Vec<(AreaId, u32)> = vec![(AreaId(u32::MAX), 0); mesh.map_or(0, |m| m.generated.len())];
    for (id, a) in model.areas.iter() {
        let n = a.joints.len();
        if let Some(m) = mesh.and_then(|m| m.areas.get(&id)).filter(|_| style.areas) {
            let Some(section) = model.shell_sections.get(a.section) else { continue };
            let color = style.area_color(model, over, id, a.section);
            let node_index: Vec<u32> = m
                .nodes
                .iter()
                .enumerate()
                .map(|(local, node)| match *node {
                    MeshNodeId::Joint(j) => joint_index.get(&j).copied().unwrap_or(0),
                    MeshNodeId::Generated(g) => {
                        if generated[g as usize].0 .0 == u32::MAX {
                            generated[g as usize] = (id, local as u32);
                        }
                        (joints.len() + g as usize) as u32
                    }
                })
                .collect();
            for (e, el) in m.elements.iter().enumerate() {
                let mut inst = AreaInstance {
                    p: [[0.0; 3]; 4],
                    thickness: section.thickness as f32,
                    color,
                    object: id.0,
                    joint_idx: [0; 4],
                    _pad: 0,
                };
                for k in 0..4 {
                    let local = el[k] as usize;
                    inst.p[k] = (DVec3::from_array(m.positions[local]) - origin).as_vec3().to_array();
                    inst.joint_idx[k] = node_index[local];
                }
                if inst.normal() == Vec3::ZERO {
                    continue;
                }
                area_instances.push(inst);
                area_elements.push(e as u32);
            }
            continue;
        }
        if n < 3 || !style.areas {
            continue;
        }
        let Some(section) = model.shell_sections.get(a.section) else { continue };
        let Some(points) = a.joints.iter().map(|&j| pos(j)).collect::<Option<Vec<_>>>() else { continue };
        if n > 4 || (!model.openings.is_empty() && !model.area_openings(id).is_empty()) {
            // A polygon area or an area with openings: triangles of the area
            // less its openings.
            let color = style.area_color(model, over, id, a.section);
            let corner_idx: Vec<u32> = a.joints.iter().map(|j| joint_index[j]).collect();
            for t in area_triangles(model, id) {
                let mut inst = AreaInstance { p: [[0.0; 3]; 4], thickness: section.thickness as f32, color, object: id.0, joint_idx: [0; 4], _pad: 0 };
                for k in 0..4 {
                    let v = DVec3::from_array(t[k.min(2)]);
                    inst.p[k] = (v - origin).as_vec3().to_array();
                    let near = (0..n).min_by(|&x, &y| points[x].distance_squared(v).total_cmp(&points[y].distance_squared(v))).unwrap_or(0);
                    inst.joint_idx[k] = corner_idx[near];
                }
                if inst.normal() == Vec3::ZERO {
                    continue;
                }
                area_instances.push(inst);
                area_elements.push(NO_ELEMENT);
            }
            continue;
        }
        let mut inst = AreaInstance {
            p: [[0.0; 3]; 4],
            thickness: section.thickness as f32,
            color: style.area_color(model, over, id, a.section),
            object: id.0,
            joint_idx: [0; 4],
            _pad: 0,
        };
        for k in 0..4 {
            let src = k.min(n - 1);
            inst.p[k] = (points[src] - origin).as_vec3().to_array();
            inst.joint_idx[k] = joint_index[&a.joints[src]];
        }
        if inst.normal() == Vec3::ZERO {
            continue;
        }
        area_instances.push(inst);
        area_elements.push(NO_ELEMENT);
    }

    SceneMeshes { origin, batches, frame_instances, frame_starts, slab: slab_prototype(), area_instances, joints, area_elements, generated }
}

/// Triangles (corner positions, counter-clockwise seen from the area's
/// normal) covering area `id` less the openings that cut it; any simple
/// polygon, concave too. Empty for a degenerate area.
pub fn area_triangles(model: &Model, id: AreaId) -> Vec<[[f64; 3]; 3]> {
    let Some(a) = model.areas.get(id) else { return Vec::new() };
    let Some(points) = a.joints.iter().map(|&j| model.joints.get(j).map(|x| x.position)).collect::<Option<Vec<_>>>() else {
        return Vec::new();
    };
    let Some(plane) = keystone_core::polygon::PolygonPlane::of_polygon(&points) else { return Vec::new() };
    let outer: Vec<[f64; 2]> = points.iter().map(|&p| plane.to2(p)).collect();
    let cutters: Vec<Vec<[f64; 2]>> = model
        .area_openings(id)
        .into_iter()
        .filter_map(|(o, _)| model.opening_points(o))
        .map(|pts| pts.iter().map(|&p| plane.to2(p)).collect())
        .collect();
    let tol = model.merge_tolerance();
    let regions = if cutters.is_empty() {
        vec![keystone_solver::polygons::Region { outer, holes: Vec::new() }]
    } else {
        keystone_solver::polygons::difference(&outer, &cutters, tol)
    };
    // Corners map back to their joints' positions (exact for warped quads).
    let to3 = |q: [f64; 2]| -> [f64; 3] {
        match points.iter().find(|&&p| {
            let r = plane.to2(p);
            (r[0] - q[0]).abs() <= tol && (r[1] - q[1]).abs() <= tol
        }) {
            Some(&p) => p,
            None => plane.to3(q),
        }
    };
    regions.iter().flat_map(keystone_solver::polygons::triangulate).map(|t| t.map(to3)).collect()
}

// ---- results -------------------------------------------------------------------

/// Deflections at `k` evenly spaced points from joint i (0) to joint j
/// (`length`), linearly interpolated between result stations. The fourth
/// component is padding for `vec4` storage-buffer alignment.
pub fn resample_deflections(frame_result: &FrameResult, length: f64, k: usize) -> Vec<[f32; 4]> {
    resample_deflections_from(frame_result, 0.0, length, k)
}

/// [`resample_deflections`] over the part of the object from `start` to
/// `start + length` (a segment of a curved frame).
pub fn resample_deflections_from(frame_result: &FrameResult, start: f64, length: f64, k: usize) -> Vec<[f32; 4]> {
    let st = &frame_result.stations;
    let d = &frame_result.deflections;
    let m = st.len().min(d.len());
    let sample = |x: f64| -> [f64; 3] {
        if m == 0 {
            return [0.0; 3];
        }
        let i = st[..m].partition_point(|&s| s <= x);
        if i == 0 {
            return d[0];
        }
        if i >= m {
            return d[m - 1];
        }
        let (x0, x1) = (st[i - 1], st[i]);
        let w = if x1 > x0 { (x - x0) / (x1 - x0) } else { 0.0 };
        std::array::from_fn(|c| d[i - 1][c] + (d[i][c] - d[i - 1][c]) * w)
    };
    (0..k)
        .map(|i| {
            let x = start + if k > 1 { length * i as f64 / (k - 1) as f64 } else { 0.0 };
            let v = sample(x);
            [v[0] as f32, v[1] as f32, v[2] as f32, 0.0]
        })
        .collect()
}

/// Ids of the frames in instance order (for mapping GPU picks or results back).
pub fn instance_frames(scene: &SceneMeshes) -> impl Iterator<Item = FrameId> + '_ {
    scene.frame_instances.iter().map(|i| FrameId(i.object))
}

/// Ids of the areas in instance order.
pub fn instance_areas(scene: &SceneMeshes) -> impl Iterator<Item = AreaId> + '_ {
    scene.area_instances.iter().map(|i| AreaId(i.object))
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::{FrameSection, Material, SectionProperties, SectionShape, ShellKind, ShellSection};

    fn shapes() -> Vec<SectionShape> {
        vec![
            SectionShape::Rectangle { depth: 0.5, width: 0.3 },
            SectionShape::Tube { depth: 0.2, width: 0.1, flange_thickness: 0.01, web_thickness: 0.008, corner_radius: 0.0 },
            SectionShape::Tube { depth: 0.2, width: 0.1, flange_thickness: 0.008, web_thickness: 0.008, corner_radius: 0.016 },
            SectionShape::ISection { depth: 0.3, flange_width: 0.15, flange_thickness: 0.0107, web_thickness: 0.0071, root_radius: 0.0 },
            SectionShape::Channel { depth: 0.2, flange_width: 0.075, flange_thickness: 0.0115, web_thickness: 0.0085, root_radius: 0.0 },
            SectionShape::Tee { depth: 0.15, flange_width: 0.15, flange_thickness: 0.014, web_thickness: 0.01, root_radius: 0.0 },
            SectionShape::Angle { depth: 0.1, width: 0.075, flange_thickness: 0.008, web_thickness: 0.01, root_radius: 0.0 },
            SectionShape::DoubleAngle { depth: 0.1, width: 0.075, flange_thickness: 0.008, web_thickness: 0.008, separation: 0.01, root_radius: 0.0 },
            SectionShape::Circle { diameter: 0.4 },
            SectionShape::Pipe { diameter: 0.2191, thickness: 0.0082 },
            SectionShape::General(SectionProperties { area: 0.01, i33: 2e-4, i22: 5e-5, torsion: 1e-6, ..Default::default() }),
        ]
    }

    const D: f64 = 0.3;
    const B: f64 = 0.15;

    fn i_section() -> SectionShape {
        SectionShape::ISection { depth: D, flange_width: B, flange_thickness: 0.0107, web_thickness: 0.0071, root_radius: 0.0 }
    }

    fn one_beam(pi: [f64; 3], pj: [f64; 3], angle: f64) -> (Model, FrameId) {
        let mut m = Model::new("test");
        let mat = m.materials.insert(Material::steel("S", 355e6, 510e6));
        let sec = m.sections.insert(FrameSection::new("I", mat, i_section()));
        let f = m.add_frame_between(pi, pj, sec);
        m.frames[f].angle = angle;
        (m, f)
    }

    #[test]
    fn curved_frames_are_drawn_segment_by_segment() {
        use keystone_core::{CurveSegments, FrameCurve};
        let (mut m, _) = one_beam([0.0, 0.0, 10.0], [1.0, 0.0, 10.0], 0.0);
        let sec = m.sections.first_id().unwrap();
        // A half-circle arch in XZ: local 2 points out of the arch on every segment.
        let c = FrameCurve { rise: [0.0, 0.0, 3.0], segments: CurveSegments::Count(6) };
        let f = keystone_core::edit::add_curved_frame(&mut m, [0.0; 3], [6.0, 0.0, 0.0], c, sec).unwrap();
        let scene = build_scene(&m, DVec3::ZERO);
        let arch: Vec<usize> = (0..scene.frame_instances.len()).filter(|&k| scene.frame_instances[k].object == f.0).collect();
        assert_eq!(arch.len(), 6);
        let chord = 6.0 * (PI_6 / 2.0).sin();
        for (n, &k) in arch.iter().enumerate() {
            let inst = scene.frame_instances[k];
            assert!((inst.length as f64 - chord).abs() < 1e-6);
            assert!((scene.frame_starts[k] - n as f64 * chord).abs() < 1e-6, "{:?}", scene.frame_starts);
            let mid = Vec3::from(inst.origin) + Vec3::from(inst.e1) * (0.5 * inst.length);
            let out = (mid - Vec3::new(3.0, 0.0, 0.0)).normalize();
            assert!(Vec3::from(inst.e2).dot(out) > 0.999, "segment {n}: e2 {:?}", inst.e2);
        }
        // Deflections are sampled over each segment's part of the object.
        let r = FrameResult { stations: vec![0.0, 6.0 * chord], forces: vec![[0.0; 6]; 2], deflections: vec![[0.0; 3], [6.0, 0.0, 0.0]] };
        let s = resample_deflections_from(&r, 2.0 * chord, chord, 3);
        assert!((s[0][0] - 2.0).abs() < 1e-5 && (s[2][0] - 3.0).abs() < 1e-5, "{s:?}");
    }

    const PI_6: f64 = std::f64::consts::PI / 6.0;

    /// Local coordinates (x = t, y, z) of a prototype vertex for a unit length.
    fn local(v: &ProtoVertex) -> DVec3 {
        DVec3::new(v.t as f64, v.yz[0] as f64, v.yz[1] as f64)
    }

    fn triangles(p: &Prototype) -> impl Iterator<Item = [&ProtoVertex; 3]> {
        p.indices.chunks(3).map(|t| [&p.vertices[t[0] as usize], &p.vertices[t[1] as usize], &p.vertices[t[2] as usize]])
    }

    #[test]
    fn top_flange_maps_to_joint_j_plus_half_depth_along_e2() {
        let origin = DVec3::new(1.0, 2.0, -0.5);
        let (pi, pj) = ([0.0, 0.0, 3.0], [6.0, 2.0, 3.5]);
        let (m, _) = one_beam(pi, pj, 0.0);
        let scene = build_scene(&m, origin);
        let inst = scene.frame_instances[0];
        let proto = &scene.batches[0].prototype;
        let e2 = Vec3::from(inst.e2).as_dvec3();
        let e3 = Vec3::from(inst.e3).as_dvec3();
        let mut checked = 0;
        for v in proto.vertices.iter().filter(|v| v.t == 1.0 && (v.yz[0] as f64 - D / 2.0).abs() < 1e-6) {
            let world = inst.place(v).as_dvec3() + origin;
            let expect = DVec3::from_array(pj) + e2 * (D / 2.0) + e3 * v.yz[1] as f64;
            assert!((world - expect).length() < 1e-5, "{world} vs {expect}");
            checked += 1;
        }
        assert!(checked >= 2);
    }

    fn world_extent(scene: &SceneMeshes) -> DVec3 {
        let inst = scene.frame_instances[0];
        let mut lo = DVec3::INFINITY;
        let mut hi = DVec3::NEG_INFINITY;
        for v in &scene.batches[0].prototype.vertices {
            let w = inst.place(v).as_dvec3();
            lo = lo.min(w);
            hi = hi.max(w);
        }
        hi - lo
    }

    #[test]
    fn horizontal_beam_web_is_vertical() {
        let (m, _) = one_beam([0.0, 0.0, 0.0], [5.0, 0.0, 0.0], 0.0);
        let scene = build_scene(&m, DVec3::ZERO);
        let inst = scene.frame_instances[0];
        assert!((Vec3::from(inst.e2) - Vec3::Z).length() < 1e-6, "e2 = {:?}", inst.e2);
        let ext = world_extent(&scene);
        assert!((ext.x - 5.0).abs() < 1e-5);
        assert!((ext.z - D).abs() < 1e-6, "depth along Z: {ext}");
        assert!((ext.y - B).abs() < 1e-6, "flanges along Y: {ext}");
    }

    #[test]
    fn angle_90_turns_web_horizontal() {
        let (m, _) = one_beam([0.0, 0.0, 0.0], [5.0, 0.0, 0.0], 90.0);
        let scene = build_scene(&m, DVec3::ZERO);
        let inst = scene.frame_instances[0];
        assert!((Vec3::from(inst.e2).abs() - Vec3::Y).length() < 1e-6, "e2 = {:?}", inst.e2);
        let ext = world_extent(&scene);
        assert!((ext.y - D).abs() < 1e-6, "depth along Y: {ext}");
        assert!((ext.z - B).abs() < 1e-6, "flanges along Z: {ext}");
    }

    #[test]
    fn prototypes_are_closed_and_wound_outward() {
        for shape in shapes() {
            let profile = shape.profile();
            let proto = section_prototype(&profile, 4);
            let area = profile.area();
            // Divergence theorem: a closed, outward-wound mesh of a unit-length
            // prism has signed volume equal to the section area.
            let volume: f64 = triangles(&proto).map(|[a, b, c]| local(a).dot(local(b).cross(local(c))) / 6.0).sum();
            assert!((volume - area).abs() <= 1e-6 * area, "{shape:?}: volume {volume} vs area {area}");
            for [a, b, c] in triangles(&proto) {
                let g = (local(b) - local(a)).cross(local(c) - local(a));
                assert!(g.length() > 0.0, "{shape:?}: degenerate triangle");
                for v in [a, b, c] {
                    let n = Vec3::from(v.n_local).as_dvec3();
                    assert!(g.dot(n) > 0.0, "{shape:?}: triangle faces against its normal");
                }
            }
            // Each end cap covers the section area exactly.
            for end in [0.0f32, 1.0] {
                let cap: f64 = triangles(&proto)
                    .filter(|t| t.iter().all(|v| v.t == end && v.n_local[0] != 0.0))
                    .map(|[a, b, c]| (local(b) - local(a)).cross(local(c) - local(a)).length() / 2.0)
                    .sum();
                assert!((cap - area).abs() <= 1e-6 * area, "{shape:?}: cap {cap} vs {area}");
            }
            assert!(proto.edge_indices.len() % 2 == 0);
            assert!(proto.edge_indices.iter().all(|&i| (i as usize) < proto.vertices.len()));
            assert!(proto.indices.iter().all(|&i| (i as usize) < proto.vertices.len()));
        }
    }

    #[test]
    fn smooth_profiles_have_radial_normals_and_no_long_edges() {
        let profile = SectionShape::Circle { diameter: 1.0 }.profile();
        let proto = section_prototype(&profile, 3);
        for v in proto.vertices.iter().filter(|v| v.n_local[0] == 0.0) {
            let r = Vec3::new(0.0, v.yz[0], v.yz[1]).normalize();
            assert!((Vec3::from(v.n_local) - r).length() < 1e-5);
        }
        // Only the two end outlines.
        assert_eq!(proto.edge_indices.len(), 2 * 2 * profile.loops[0].len());
    }

    #[test]
    fn rounded_tube_arcs_shade_smoothly_without_edge_lines() {
        let shape = SectionShape::Tube { depth: 0.2, width: 0.1, flange_thickness: 0.008, web_thickness: 0.008, corner_radius: 0.016 };
        let profile = shape.profile();
        let proto = section_prototype(&profile, 3);
        // Only the end outlines of the two loops: no longitudinal lines on the arcs.
        let points: usize = profile.loops.iter().map(Vec::len).sum();
        assert_eq!(proto.edge_indices.len(), 2 * 2 * points);
        // Arc points carry one normal on both sides (no crease).
        let arc_point = profile.loops[0][1];
        let normals: Vec<Vec3> = proto
            .vertices
            .iter()
            .filter(|v| v.n_local[0] == 0.0 && (v.yz[0] - arc_point[0] as f32).abs() < 1e-7 && (v.yz[1] - arc_point[1] as f32).abs() < 1e-7)
            .map(|v| Vec3::from(v.n_local))
            .collect();
        assert!(normals.len() >= 2);
        assert!(normals.iter().all(|n| (*n - normals[0]).length() < 1e-6));
        // A square tube keeps its four longitudinal corner lines per loop.
        let square = SectionShape::Tube { depth: 0.2, width: 0.1, flange_thickness: 0.008, web_thickness: 0.008, corner_radius: 0.0 }.profile();
        let proto = section_prototype(&square, 3);
        assert_eq!(proto.edge_indices.len(), 2 * 2 * 8 + 2 * 8 * 3);
    }

    #[test]
    fn triangulates_multiple_holes() {
        let outer = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 4.0], [0.0, 4.0]];
        let hole = |y: f64| vec![[y, 1.0], [y, 3.0], [y + 2.0, 3.0], [y + 2.0, 1.0]];
        let loops = vec![outer, hole(1.0), hole(4.0), hole(7.0)];
        let flat: Vec<[f64; 2]> = loops.iter().flatten().copied().collect();
        let tris = triangulate(&loops);
        let area: f64 = tris.iter().map(|t| cross(flat[t[0] as usize], flat[t[1] as usize], flat[t[2] as usize]) / 2.0).sum();
        assert!((area - (40.0 - 12.0)).abs() < 1e-9, "area {area}");
        assert!(tris.iter().all(|t| cross(flat[t[0] as usize], flat[t[1] as usize], flat[t[2] as usize]) > 0.0));
    }

    #[test]
    fn slab_prototype_is_closed_unit_prism() {
        let slab = slab_prototype();
        let local = |v: &ProtoVertex| DVec3::new(v.yz[0] as f64, v.yz[1] as f64, v.t as f64);
        let volume: f64 = triangles(&slab).map(|[a, b, c]| local(a).dot(local(b).cross(local(c))) / 6.0).sum();
        assert!((volume - 1.0).abs() < 1e-9, "volume {volume}");
        for [a, b, c] in triangles(&slab) {
            let g = (local(b) - local(a)).cross(local(c) - local(a));
            assert!(g.dot(Vec3::from(a.n_local).as_dvec3()) > 0.0);
        }
    }

    #[test]
    fn area_instances_follow_the_shell_normal() {
        let mut m = Model::new("slab");
        let mat = m.materials.insert(Material::concrete("C", 30e6));
        let ss = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, 0.2));
        let js: Vec<JointId> =
            [[0.0, 0.0, 3.0], [4.0, 0.0, 3.0], [4.0, 5.0, 3.0], [0.0, 5.0, 3.0]].iter().map(|&p| m.add_joint(p)).collect();
        m.add_area(js.clone(), ss);
        m.add_area(js[..3].to_vec(), ss);
        let origin = DVec3::new(2.0, 2.0, 0.0);
        let scene = build_scene(&m, origin);
        assert_eq!(scene.area_instances.len(), 2);
        let quad = scene.area_instances[0];
        assert!((quad.normal() - Vec3::Z).length() < 1e-6);
        let top = scene.slab.vertices.iter().find(|v| v.t > 0.0 && v.yz == [1.0, 1.0]).unwrap();
        let w = quad.place(top).as_dvec3() + origin;
        assert!((w - DVec3::new(4.0, 5.0, 3.1)).length() < 1e-6, "{w}");
        let tri = scene.area_instances[1];
        assert_eq!(tri.p[3], tri.p[2]);
        assert_eq!(tri.joint_idx[3], tri.joint_idx[2]);
        assert_eq!(scene.joints[tri.joint_idx[1] as usize], js[1]);
    }

    #[test]
    fn polygon_areas_and_openings_are_drawn_as_triangles_of_what_remains() {
        let mut m = Model::new("slab");
        let mat = m.materials.insert(Material::concrete("C", 30e6));
        let ss = m.shell_sections.insert(ShellSection::new("S", mat, ShellKind::Shell, 0.2));
        let l = [[0.0, 0.0, 3.0], [4.0, 0.0, 3.0], [4.0, 2.0, 3.0], [2.0, 2.0, 3.0], [2.0, 4.0, 3.0], [0.0, 4.0, 3.0]];
        let js: Vec<JointId> = l.iter().map(|&p| m.add_joint(p)).collect();
        let a = m.add_area(js, ss);
        let area_of = |t: &[[f64; 3]; 3]| 0.5 * (DVec3::from(t[1]) - DVec3::from(t[0])).cross(DVec3::from(t[2]) - DVec3::from(t[0])).z;
        let total: f64 = area_triangles(&m, a).iter().map(area_of).sum();
        assert!((total - 12.0).abs() < 1e-9, "{total}");
        let o: Vec<JointId> = [[0.5, 0.5, 3.0], [1.5, 0.5, 3.0], [1.5, 1.5, 3.0], [0.5, 1.5, 3.0]].iter().map(|&p| m.add_joint(p)).collect();
        m.add_opening(o);
        let tris = area_triangles(&m, a);
        assert!(tris.iter().all(|t| area_of(t) > 0.0), "counter-clockwise from +3");
        assert!((tris.iter().map(area_of).sum::<f64>() - 11.0).abs() < 1e-9);
        let scene = build_scene(&m, DVec3::ZERO);
        assert_eq!(scene.area_instances.len(), tris.len());
        assert!(scene.area_instances.iter().all(|i| i.p[3] == i.p[2] && (i.normal() - Vec3::Z).length() < 1e-6));
        // Picking: the opening is empty.
        let pick = crate::picking::PickScene::from_model(&m);
        let down = |x: f64, y: f64| crate::Ray { origin: DVec3::new(x, y, 10.0), dir: DVec3::NEG_Z };
        assert!(pick.ray_pick(&down(1.0, 1.0), crate::picking::PickMode::Solid).is_none());
        assert!(pick.ray_pick(&down(3.0, 1.0), crate::picking::PickMode::Solid).is_some());
        assert!(pick.ray_pick(&down(3.0, 3.0), crate::picking::PickMode::Solid).is_none(), "outside the L");
    }

    #[test]
    fn instances_are_grouped_by_section() {
        let mut m = Model::new("groups");
        let mat = m.materials.insert(Material::steel("S", 355e6, 510e6));
        let s1 = m.sections.insert(FrameSection::new("A", mat, SectionShape::Rectangle { depth: 0.4, width: 0.2 }));
        let s2 = m.sections.insert(FrameSection::new("B", mat, i_section()));
        let f1 = m.add_frame_between([0.0, 0.0, 0.0], [0.0, 0.0, 3.0], s2);
        let f2 = m.add_frame_between([0.0, 0.0, 3.0], [5.0, 0.0, 3.0], s1);
        let f3 = m.add_frame_between([5.0, 0.0, 0.0], [5.0, 0.0, 3.0], s2);
        let scene = build_scene(&m, DVec3::ZERO);
        assert_eq!(scene.batches.len(), 2);
        assert_eq!((scene.batches[0].section, scene.batches[0].instances.clone()), (s1, 0..1));
        assert_eq!((scene.batches[1].section, scene.batches[1].instances.clone()), (s2, 1..3));
        assert_eq!(instance_frames(&scene).collect::<Vec<_>>(), vec![f2, f1, f3]);
        assert_eq!(scene.frame_instances[0].color, section_color(s1));
        // Vertical member: local 2 follows the solver's convention.
        let col = scene.frame_instances[1];
        assert!((Vec3::from(col.e1) - Vec3::Z).length() < 1e-6);
        assert_eq!(bytemuck::cast_slice::<FrameInstance, u8>(&scene.frame_instances).len(), 3 * 64);
    }

    /// A tapered section is drawn with its depth changing along the frame:
    /// haunches of absolute length give one batch per frame length, the
    /// profile follows the interpolated shape exactly (kink at the haunch
    /// end), and a taper between different kinds scales the start outline.
    #[test]
    fn tapered_sections_are_swept_through_their_shapes() {
        use keystone_core::{Taper, TaperSegment, TaperVariation, InertiaVariation};
        let mut m = Model::new("taper");
        let mat = m.materials.insert(Material::steel("S", 355e6, 510e6));
        let shallow = i_section();
        let d = D;
        let deep = SectionShape::ISection { depth: 2.0 * D, flange_width: B, flange_thickness: 0.0107, web_thickness: 0.0071, root_radius: 0.0 };
        let haunch = Taper {
            segments: vec![TaperSegment { length: 1.5, absolute: true, ..TaperSegment::to(shallow.clone()) }, TaperSegment::to(shallow.clone())],
        };
        let s = m.sections.insert(FrameSection::tapered("H", mat, deep.clone(), haunch));
        m.add_frame_between([0.0, 0.0, 0.0], [6.0, 0.0, 0.0], s);
        m.add_frame_between([0.0, 5.0, 0.0], [6.0, 5.0, 0.0], s);
        m.add_frame_between([0.0, 9.0, 0.0], [9.0, 9.0, 0.0], s);
        let scene = build_scene(&m, DVec3::ZERO);
        assert_eq!(scene.batches.len(), 2, "two frame lengths");
        assert_eq!(scene.batches[0].instances.len() + scene.batches[1].instances.len(), 3);
        let depth_at = |proto: &Prototype, t: f32| -> f32 {
            let ys = proto.vertices.iter().filter(|v| (v.t - t).abs() < 1e-6).map(|v| v.yz[0]);
            ys.clone().fold(f32::MIN, f32::max) - ys.fold(f32::MAX, f32::min)
        };
        let six = &scene.batches[0].prototype;
        assert!((depth_at(six, 0.0) - 2.0 * d as f32).abs() < 1e-5);
        assert!((depth_at(six, 0.25) - d as f32).abs() < 1e-5, "the haunch ends 1.5 m along a 6 m frame");
        assert!((depth_at(six, 1.0) - d as f32).abs() < 1e-5);
        assert!((depth_at(six, 0.125) - 1.5 * d as f32).abs() < 1e-5);
        // Different kinds of shape: the start outline scaled to the end's.
        let rect = SectionShape::Rectangle { depth: 0.5 * d, width: 0.1 };
        let mixed = FrameSection::tapered(
            "M",
            mat,
            deep,
            Taper {
                segments: vec![TaperSegment {
                    variation: TaperVariation::Properties { i33: InertiaVariation::Cubic, i22: InertiaVariation::Linear },
                    ..TaperSegment::to(rect)
                }],
            },
        );
        let profiles = tapered_profiles(&mixed, 4.0, (0.0, 0.0));
        let (lo, hi) = profiles.last().unwrap().1.bounds();
        assert!((hi[0] - lo[0] - 0.5 * d).abs() < 1e-9 && (hi[1] - lo[1] - 0.1).abs() < 1e-9);
        assert!(profiles.iter().all(|(_, p)| p.loops[0].len() == profiles[0].1.loops[0].len()));
    }

    #[test]
    fn resample_matches_stations() {
        let r = FrameResult {
            stations: vec![0.0, 1.0, 2.5, 4.0],
            forces: vec![[0.0; 6]; 4],
            deflections: vec![[0.0, 0.0, 0.0], [1.0, -2.0, 0.5], [2.0, -1.0, 0.0], [0.0, 3.0, -1.0]],
        };
        let s = resample_deflections(&r, 4.0, 5);
        assert_eq!(s.len(), 5);
        assert_eq!(s[0], [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(s[4], [0.0, 3.0, -1.0, 0.0]);
        assert_eq!(s[1], [1.0, -2.0, 0.5, 0.0]);
        // x = 2.0 lies two thirds of the way from station 1.0 to 2.5.
        let w = 2.0 / 3.0;
        assert!((s[2][0] - (1.0 + w) as f32).abs() < 1e-6);
        assert!((s[2][1] - (-2.0 + w) as f32).abs() < 1e-6);
        assert!(resample_deflections(&FrameResult { stations: vec![], forces: vec![], deflections: vec![] }, 1.0, 3)
            .iter()
            .all(|v| *v == [0.0; 4]));
    }

    #[test]
    fn styled_scene_leaves_out_classes_and_recolours() {
        let m = keystone_core::templates::slab_building(1, 6.0, 1, 5.0, 1, 3.5, 1);
        let full = build_scene(&m, DVec3::ZERO);
        let style = SceneStyle { colors: ColorMode::ObjectType, areas: false, ..SceneStyle::default() };
        assert_ne!(style.key(), SceneStyle::default().key());
        let scene = build_scene_styled(&m, DVec3::ZERO, &style);
        assert_eq!(scene.frame_instances.len(), full.frame_instances.len());
        assert!(scene.area_instances.is_empty());
        for (inst, f) in scene.frame_instances.iter().zip(instance_frames(&scene)) {
            let (a, b) = m.frame_endpoints(f);
            assert_eq!(inst.color, ObjectType::of_frame(a, b).color());
        }
        // Columns and beams are told apart; slabs face up.
        assert_eq!(ObjectType::of_frame([0.0; 3], [0.0, 0.0, 3.0]), ObjectType::Column);
        assert_eq!(ObjectType::of_frame([0.0; 3], [6.0, 0.0, 0.1]), ObjectType::Beam);
        assert_eq!(ObjectType::of_frame([0.0; 3], [3.0, 0.0, 3.0]), ObjectType::Brace);
        assert_eq!(ObjectType::of_area(&[[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]]), ObjectType::Slab);
        assert_eq!(ObjectType::of_area(&[[0.0; 3], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 0.0, 1.0]]), ObjectType::Wall);
        // By material: the slab and the concrete frames share a colour.
        let slab = m.areas.first_id().unwrap();
        let conc = m.shell_sections[m.areas[slab].section].material;
        assert_eq!(area_color(&m, slab, ColorMode::Material), Some(material_color(conc)));
    }

    #[test]
    fn colour_by_group() {
        use keystone_core::groups::{ObjectRef as O, ObjectSet};
        let mut m = keystone_core::templates::slab_building(1, 6.0, 1, 5.0, 1, 3.5, 1);
        let frames: Vec<FrameId> = m.frames.ids().collect();
        let slab = m.areas.first_id().unwrap();
        let a = m.add_group("A", &ObjectSet { frames: [frames[0]].into(), ..Default::default() });
        let b = m.add_group("B", &ObjectSet { frames: [frames[0], frames[1]].into(), areas: [slab].into(), ..Default::default() });
        // A member set in group A colours its frames.
        let set = m.member_sets.insert(keystone_core::MemberSet { name: "MS".into(), frames: vec![frames[2]] });
        m.add_to_group(a, &ObjectSet { member_sets: [set].into(), ..Default::default() });
        let (ca, cb) = (group_color(&m, a), group_color(&m, b));
        assert_ne!(ca, cb);
        // The first group of the list wins; objects in no group are grey.
        assert_eq!(group_of(&m, O::Frame(frames[0]), None), Some(a));
        assert_eq!(frame_color(&m, frames[0], ColorMode::Group), Some(ca));
        assert_eq!(frame_color(&m, frames[1], ColorMode::Group), Some(cb));
        assert_eq!(frame_color(&m, frames[2], ColorMode::Group), Some(ca), "through the member set");
        assert_eq!(frame_color(&m, frames[3], ColorMode::Group), Some(UNGROUPED));
        assert_eq!(area_color(&m, slab, ColorMode::Group), Some(cb));
        // Only some groups shown: the next shown group takes over.
        let only_b = BTreeSet::from([b]);
        assert_eq!(group_of(&m, O::Frame(frames[0]), Some(&only_b)), Some(b));
        let o = group_override(&m, Some(&only_b), 7);
        assert_eq!((o.frames.get(&frames[0]), o.frames.get(&frames[2]), o.area(slab)), (Some(&cb), None, Some(cb)));
        assert_eq!(o.other, UNGROUPED);
        // The scene: by group without an override uses every group; with
        // one, the override (areas included).
        let style = SceneStyle { colors: ColorMode::Group, ..SceneStyle::default() };
        let scene = build_scene_styled(&m, DVec3::ZERO, &style);
        for (inst, f) in scene.frame_instances.iter().zip(instance_frames(&scene)) {
            assert_eq!(inst.color, frame_color(&m, f, ColorMode::Group).unwrap());
        }
        assert!(scene.area_instances.iter().all(|i| i.color == cb));
        let style = SceneStyle { colors: ColorMode::Group, frame_colors: Some(std::sync::Arc::new(o)), ..SceneStyle::default() };
        let scene = build_scene_styled(&m, DVec3::ZERO, &style);
        for (inst, f) in scene.frame_instances.iter().zip(instance_frames(&scene)) {
            assert_eq!(inst.color, if f == frames[0] || f == frames[1] { cb } else { UNGROUPED });
        }
        // A design override (frames only) leaves the areas in their mode colour.
        let design = ColorOverride { key: 1, frames: HashMap::new(), other: 0, ..Default::default() };
        let style = SceneStyle { frame_colors: Some(std::sync::Arc::new(design)), ..SceneStyle::default() };
        let scene = build_scene_styled(&m, DVec3::ZERO, &style);
        assert!(scene.area_instances.iter().all(|i| i.color == shell_color(m.areas[slab].section)));
    }
}
