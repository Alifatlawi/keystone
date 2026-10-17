//! Analysis-time meshing of area objects.
//!
//! Areas stay single objects in the model. At analysis time every area whose
//! mesh setting ([`keystone_core::AreaMesh`]) is not "none" is divided into
//! shell elements; results are reported per area object again. The steps:
//!
//! 1. **Features** (per meshed area, in its mean plane): joints used by other
//!    objects (frame ends, other areas' corners, supports, loads) lying on
//!    its edges or inside it; lines lying in it (frames, edges of other
//!    areas and, for the "Auto" method, the grid lines crossing it).
//! 2. **Regions:** lines that cross the area from edge to edge cut it into
//!    regions (cells); lines that end inside it and joints inside it are
//!    kept as constraints of the region containing them.
//! 3. **Edges:** every region edge is split at every point of interest lying
//!    on it (from any area), giving *sub-edges* between two points. A
//!    sub-edge is divided into one number of segments shared by every region
//!    using it, the largest any of them asks for (so neighbouring meshes are
//!    conforming: the same nodes on shared edges).
//! 4. **Balancing:** a convex four-sided region without constraints is
//!    meshed by mapping when its opposite sides have equal numbers of
//!    segments; the smaller side is raised until they do (a region that
//!    cannot be balanced is meshed as a general region). General regions ask
//!    for an even number of segments on each sub-edge (their quadrilateral
//!    mesher needs it).
//! 5. **Meshing:** [`mapped`] for balanced four-sided regions, otherwise
//!    [`unstructured`] (constrained Delaunay triangulation, pairing into
//!    quadrilaterals, splitting into an all-quadrilateral mesh).
//! 6. **Joints:** points of interest that are model joints stay those
//!    joints; all other nodes become generated joints. A generated joint
//!    gets the diaphragm and the joint constraints (welds excepted) shared
//!    by all corners of its area (corners without local axes) and, with
//!    "restrain edges", the restraints shared by the two corners of its edge.
//! 7. **Edge constraints:** a generated joint lying on an edge of an area
//!    that is not meshed (one element) is tied to that edge: its six
//!    displacements are interpolated linearly between the edge's two
//!    joints (a multi-point constraint in the DOF map), so the meshed
//!    neighbour does not hang free along it.
//!
//! Frames along meshed edges are split at the new joints by the frame
//! meshing ([`super::frame_mesh`]), so beams and slabs are connected.
//!
//! **Curved edges** (`Area::curves`): an arc edge is divided into chords
//! whose ends lie on the arc (the arc's own segments, or more so that no
//! chord is longer than the element size), and the chords are the area's
//! boundary; the points between the corners become mesh nodes. Areas
//! sharing an arc edge divide it alike (the finest any of them asks for), so
//! their meshes stay conforming. "Restrain edges" restrains the nodes of an
//! arc as the two corners of the arc share.
//!
//! **Openings** ([`keystone_core::Opening`]) are holes: the edges of every
//! opening cutting an area are lines of that area (clipped to it), and the
//! area is cut into the faces of the plane graph of its edges and lines
//! ([`planar`]); faces inside an opening are dropped, lines that do not
//! bound a face become constraints of the face they lie in, and the
//! outlines of pieces lying inside a face are its holes. Faces with holes
//! are meshed by the general mesher (the holes' edges constrained, no
//! element inside). Areas without openings are cut as before.

pub(crate) mod cdt;
mod divide;
pub(crate) mod geometry;
mod mapped;
pub(crate) mod planar;
mod regions;
mod unstructured;

use divide::*;
use regions::*;

use crate::error::AnalysisError;
use crate::results::{AnalysisMesh, MeshNodeId, MeshSummary, MeshedArea, element_quality};
use geometry::*;
use keystone_core::*;
use keystone_core::message::ObjectRef;
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap, HashSet};

/// A node of a region mesh: one of the fixed nodes handed to the mesher, or
/// a node the mesher made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Node {
    Fixed(u32),
    New(u32),
}

/// A generated joint (not in the model).
#[derive(Debug, Clone)]
pub(crate) struct GeneratedJoint {
    pub position: P3,
    /// The object that made it.
    pub owner: NodeOwner,
    pub restraint: [bool; 6],
    pub diaphragm: Option<DiaphragmId>,
    /// Joint constraints that every corner of an area it belongs to is in
    /// (welds excepted), ascending.
    pub constraints: Vec<ConstraintId>,
}

/// What generated an analysis node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum NodeOwner {
    /// The mesh of an area.
    Area(AreaId),
    /// A segment point of a curved frame, at relative position `t` along it.
    Frame(FrameId, f64),
    /// The node area `.0` has of its own along a hinged edge, tied to line node `.1`.
    Hinge(AreaId, usize),
}

impl GeneratedJoint {
    /// The area whose mesh made it.
    pub(crate) fn area(&self) -> Option<AreaId> {
        match self.owner {
            NodeOwner::Area(a) => Some(a),
            NodeOwner::Frame(..) | NodeOwner::Hinge(..) => None,
        }
    }
}

/// The displacements of `node` are (1 − t)·u(a) + t·u(b) (node indices).
#[derive(Debug, Clone, Copy)]
pub(crate) struct EdgeConstraint {
    pub node: usize,
    pub a: usize,
    pub b: usize,
    pub t: f64,
}

/// A meshed area: elements as node indices of the analysis (model joints
/// 0..n, then generated joints).
#[derive(Debug, Clone)]
pub(crate) struct AreaElements {
    pub elements: Vec<[usize; 4]>,
}

/// The mesh as the analysis uses it.
#[derive(Debug, Clone, Default)]
pub(crate) struct BuiltMesh {
    pub generated: Vec<GeneratedJoint>,
    pub areas: HashMap<AreaId, AreaElements>,
    pub constraints: Vec<EdgeConstraint>,
    pub warnings: Vec<Message>,
    /// The mesh for display and results.
    pub public: AnalysisMesh,
}

// ---------------------------------------------------------------------------
// Per-area data.

struct AreaWork {
    id: AreaId,
    mesh: AreaMesh,
    plane: Plane,
    /// Corner pool ids and 2D positions (counter-clockwise).
    corners: Vec<usize>,
    poly: Vec<P2>,
    /// 3D corner positions (for points on edges and warped areas).
    corners3: Vec<P3>,
    warped: bool,
    /// Lines in the area as pool-id polylines.
    lines: Vec<Vec<usize>>,
    /// Required interior points (pool ids).
    interior: Vec<usize>,
    /// Openings cutting the area, as polygons in its plane.
    openings: Vec<Vec<P2>>,
    /// Per boundary edge (from `corners[k]` to the next): the pool ids of the
    /// corner joints of the area edge it lies on, and whether it is a chord
    /// of an arc (a curved edge).
    edge_ends: Vec<(usize, usize)>,
    arc_chord: Vec<bool>,
}

/// One region (cell) of a meshed area.
#[derive(Debug, Clone)]
struct Region {
    area: usize,
    /// Boundary pool ids, counter-clockwise.
    boundary: Vec<usize>,
    constraints: Vec<Vec<usize>>,
    interior: Vec<usize>,
    /// Holes (openings, or pieces of other lines enclosed by the region), pool ids.
    holes: Vec<Vec<usize>>,
    /// Indices into `boundary` of the four corners when mapped meshing applies.
    mapped: Option<[usize; 4]>,
}

fn key(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

/// The joints that analysis-time meshing must keep as nodes when they lie on
/// or in a meshed area (like the frame meshing's rule).
fn used_joints(model: &Model, index: &HashMap<JointId, usize>) -> Vec<bool> {
    let mut used = vec![false; index.len()];
    let mut mark = |j: JointId| {
        if let Some(&k) = index.get(&j) {
            used[k] = true;
        }
    };
    for f in model.frames.values() {
        mark(f.joint_i);
        mark(f.joint_j);
    }
    for a in model.areas.values() {
        a.joints.iter().for_each(|&j| mark(j));
    }
    for (id, j) in model.joints.iter() {
        let any = |v: &[f64; 6]| v.iter().any(|&x| x != 0.0);
        if j.restraint.iter().any(|&r| r) || any(&j.spring) || any(&j.mass) || j.diaphragm.is_some() {
            mark(id);
        }
    }
    model.joint_loads.iter().for_each(|l| mark(l.joint));
    model.joint_displacements.iter().for_each(|l| mark(l.joint));
    // Corners of openings become mesh nodes of the areas they cut.
    model.openings.values().flat_map(|o| o.joints.iter()).for_each(|&j| mark(j));
    used
}

/// The number of chords each curved area edge is divided into for the mesh,
/// by the corner joints of the edge (either order): the arc's own segments,
/// or more so that no chord exceeds the element size of any meshed area
/// using the edge.
fn arc_counts(model: &Model, meshed: &[(AreaId, AreaMesh)]) -> HashMap<(JointId, JointId), usize> {
    let mut out: HashMap<(JointId, JointId), usize> = HashMap::new();
    for &(id, _) in meshed {
        let a = &model.areas[id];
        let n = a.joints.len();
        for k in 0..n {
            let Some(c) = a.curve(k) else { continue };
            let (ja, jb) = (a.joints[k], a.joints[(k + 1) % n]);
            let (Some(pa), Some(pb)) = (model.joints.get(ja), model.joints.get(jb)) else { continue };
            let Some(arc) = c.arc(pa.position, pb.position) else { continue };
            let count = model.arc_divisions(id, c, &arc);
            let e = out.entry((ja.min(jb), ja.max(jb))).or_insert(1);
            *e = (*e).max(count);
        }
    }
    out
}

/// True when any area of the model is meshed at analysis time.
pub(crate) fn any_meshed(model: &Model) -> bool {
    model.areas.iter().any(|(id, _)| !model.area_mesh(id).method.is_none())
}

/// Builds the analysis mesh. `joint_ids[k]` is node k and `positions[k]` its
/// position (model joints only).
pub(crate) fn build(model: &Model, joint_ids: &[JointId], positions: &[P3]) -> Result<BuiltMesh, AnalysisError> {
    let mut out = BuiltMesh::default();
    let meshed: Vec<(AreaId, AreaMesh)> = model.areas.ids().map(|id| (id, model.area_mesh(id))).filter(|(_, m)| !m.method.is_none()).collect();
    if meshed.is_empty() {
        return Ok(out);
    }
    let tol = model.merge_tolerance();
    let index: HashMap<JointId, usize> = joint_ids.iter().enumerate().map(|(k, &j)| (j, k)).collect();
    let used = used_joints(model, &index);
    let err = |name: &str, msg: String| AnalysisError::InvalidModel(format!("area '{name}': {msg}"));

    // Spatial index of the used joints.
    let (lo, hi) = model.bounds();
    let extent = dist3(lo, hi).max(1e-9);
    let n_used = used.iter().filter(|&&u| u).count().max(1);
    let mut joints_grid = PointGrid::new((extent / (n_used as f64).cbrt()).max(100.0 * tol));
    for (k, p) in positions.iter().enumerate() {
        if used[k] {
            joints_grid.insert(k, *p);
        }
    }
    let mut pool = Pool { pos: Vec::new(), joint: Vec::new(), grid: PointGrid::new((extent / 64.0).max(10.0 * tol)), tol };
    let arcs = arc_counts(model, &meshed);

    // 1. Features of every meshed area.
    let mut works: Vec<AreaWork> = Vec::with_capacity(meshed.len());
    for &(id, mesh) in &meshed {
        let area = &model.areas[id];
        // The boundary: the corners, with the points of curved edges between
        // them (`edge_of[k]`: the area edge boundary point k starts).
        let mut corners3: Vec<P3> = Vec::with_capacity(area.joints.len());
        let mut corner_joint: Vec<Option<usize>> = Vec::with_capacity(area.joints.len());
        let mut edge_of: Vec<usize> = Vec::with_capacity(area.joints.len());
        let nj = area.joints.len();
        for k in 0..nj {
            let (ja, jb) = (area.joints[k], area.joints[(k + 1) % nj]);
            let (pa, pb) = (positions[index[&ja]], positions[index[&jb]]);
            corners3.push(pa);
            corner_joint.push(Some(index[&ja]));
            edge_of.push(k);
            let Some(c) = area.curve(k) else { continue };
            let Some(arc) = c.arc(pa, pb) else { continue };
            let count = arcs.get(&(ja.min(jb), ja.max(jb))).copied().unwrap_or(1);
            let pts = arc.points(count);
            for &p in &pts[1..pts.len() - 1] {
                corners3.push(p);
                corner_joint.push(None);
                edge_of.push(k);
            }
        }
        let plane = Plane::of_polygon(&corners3).ok_or_else(|| err(&area.name, "it is degenerate".into()))?;
        let mut poly: Vec<P2> = corners3.iter().map(|&p| plane.to2(p)).collect();
        if signed_area(&poly) < 0.0 {
            // Newell's normal makes the polygon counter-clockwise; guard anyway.
            poly.reverse();
        }
        if !is_simple(&poly, tol) {
            return Err(err(&area.name, "its edges cross or touch (not a simple polygon)".into()));
        }
        let size = signed_area(&poly).abs().sqrt();
        let off = corners3.iter().map(|&p| plane.height(p).abs()).fold(0.0, f64::max);
        let warped = off > tol.max(1e-4 * size);
        if warped && (area.joints.len() > 4 || area.is_curved()) {
            return Err(err(&area.name, format!("a polygon area or an area with curved edges must be plane (a corner is {off:.3} m out of plane)")));
        }
        let corners: Vec<usize> = corners3.iter().zip(&corner_joint).map(|(&p, &j)| pool.add(p, j, j.map(|k| positions[k]))).collect();
        // Pool ids of the corner joints of each boundary edge's area edge.
        let joint_pool: Vec<usize> = (0..corners.len()).filter(|&k| corner_joint[k].is_some()).map(|k| corners[k]).collect();
        let edge_ends: Vec<(usize, usize)> = edge_of.iter().map(|&e| (joint_pool[e], joint_pool[(e + 1) % nj])).collect();
        let arc_chord: Vec<bool> = edge_of.iter().map(|&e| area.curve(e).is_some()).collect();
        let openings: Vec<Vec<P2>> = model
            .area_openings(id)
            .into_iter()
            .filter_map(|(o, _)| model.openings[o].joints.iter().map(|j| index.get(j).map(|&k| plane.to2(positions[k]))).collect())
            .collect();
        if warped && !openings.is_empty() {
            return Err(err(&area.name, format!("an area with openings must be plane (a corner is {off:.3} m out of plane)")));
        }
        let mut work = AreaWork { id, mesh, plane, corners, poly, corners3, warped, lines: Vec::new(), interior: Vec::new(), openings, edge_ends, arc_chord };
        if !warped {
            collect_features(model, &mut work, &index, positions, &joints_grid, &mut pool, tol);
        } else {
            out.warnings.push(
                Message::warning(format!(
                    "Area '{}' is warped ({:.1} % of its size) and is meshed by mapping its corners: frames, joints and edges of other areas inside it are not connected to its mesh",
                    area.name,
                    100.0 * off / size
                ))
                .object(ObjectRef::Area(id))
                .cause("its corners do not lie in one plane")
                .help("Move the corners into one plane or divide the area into plane parts (Edit › Divide areas) if objects inside it must connect to it."),
            );
        }
        works.push(work);
    }
    // Joints used by others lying on meshed area edges (incl. other areas' corners).
    for w in &works {
        let n = w.corners3.len();
        for k in 0..n {
            let (a, b) = (w.corners3[k], w.corners3[(k + 1) % n]);
            let lo = [a[0].min(b[0]) - tol, a[1].min(b[1]) - tol, a[2].min(b[2]) - tol];
            let hi = [a[0].max(b[0]) + tol, a[1].max(b[1]) + tol, a[2].max(b[2]) + tol];
            let mut hits = Vec::new();
            joints_grid.in_box(lo, hi, |j| {
                if on_segment(positions[j], a, b, tol).is_some() {
                    hits.push(j);
                }
            });
            hits.sort_unstable();
            for j in hits {
                pool.add(positions[j], Some(j), Some(positions[j]));
            }
        }
    }
    let mut pool_grid = PointGrid::new((extent / (pool.pos.len() as f64).cbrt().max(1.0)).max(100.0 * tol));
    for (k, p) in pool.pos.iter().enumerate() {
        pool_grid.insert(k, *p);
    }

    // 2. Regions.
    let mut regions: Vec<Region> = Vec::new();
    for (wi, w) in works.iter().enumerate() {
        let boundary = boundary_loop(w, &pool, &pool_grid, tol);
        let mut cells = if w.openings.is_empty() {
            cut_regions(wi, w, boundary, &pool, tol)
        } else {
            cut_regions_with_openings(wi, w, &boundary, &pool, tol).map_err(|e| err(&model.areas[w.id].name, e))?
        };
        regions.append(&mut cells);
    }

    // 3. Sub-edges and the number of segments each asks for.
    let mut count: BTreeMap<(usize, usize), u32> = BTreeMap::new();
    let mut initial: BTreeMap<(usize, usize), u32> = BTreeMap::new();
    for r in &regions {
        let w = &works[r.area];
        for (a, b) in region_edges(r) {
            let wish = wish(w, pool.pos[a], pool.pos[b]);
            let c = count.entry(key(a, b)).or_insert(0);
            *c = (*c).max(wish);
        }
    }
    for (k, v) in &count {
        initial.insert(*k, *v);
    }
    let mut general: Vec<bool> = regions.iter().map(|r| r.mapped.is_none()).collect();

    // 4. Balancing.
    balance(&mut regions, &mut general, &mut count, &initial, &pool);

    // 5. Mesh every region (in parallel); edge nodes are shared by key.
    let meshes: Vec<Result<RegionOut, String>> = regions
        .par_iter()
        .enumerate()
        .map(|(k, r)| mesh_region(r, general[k], &works[r.area], &pool, &count))
        .collect();

    // 6. Joints and elements.
    let nm = joint_ids.len();
    let mut node_of_pool: HashMap<usize, usize> = HashMap::new();
    let mut node_of_edge: HashMap<((usize, usize), u32), usize> = HashMap::new();
    let mut generated: Vec<GeneratedJoint> = Vec::new();
    let mut elements_of: Vec<Vec<[usize; 4]>> = vec![Vec::new(); works.len()];
    let mut methods: Vec<Vec<&'static str>> = vec![Vec::new(); works.len()];
    let mut triangle_regions: HashSet<usize> = HashSet::new();
    for (k, (r, m)) in regions.iter().zip(meshes).enumerate() {
        let w = &works[r.area];
        let m = m.map_err(|e| err(&model.areas[w.id].name, format!("the mesh could not be made ({e})")))?;
        methods[r.area].push(if general[k] { "free" } else { "mapped" });
        let mut new_nodes = Vec::with_capacity(m.new_nodes.len());
        for p in &m.new_nodes {
            generated.push(GeneratedJoint { position: *p, owner: NodeOwner::Area(w.id), restraint: [false; 6], diaphragm: None, constraints: Vec::new() });
            new_nodes.push(nm + generated.len() - 1);
        }
        let mut resolve = |f: &FixedRef, generated: &mut Vec<GeneratedJoint>| -> usize {
            match *f {
                FixedRef::Pool(p) => *node_of_pool.entry(p).or_insert_with(|| match pool.joint[p] {
                    Some(j) => j,
                    None => {
                        generated.push(GeneratedJoint { position: pool.pos[p], owner: NodeOwner::Area(w.id), restraint: [false; 6], diaphragm: None, constraints: Vec::new() });
                        nm + generated.len() - 1
                    }
                }),
                FixedRef::Edge(key, i) => *node_of_edge.entry((key, i)).or_insert_with(|| {
                    let n = count[&key];
                    generated.push(GeneratedJoint {
                        position: lerp3(pool.pos[key.0], pool.pos[key.1], i as f64 / n as f64),
                        owner: NodeOwner::Area(w.id),
                        restraint: [false; 6],
                        diaphragm: None,
                        constraints: Vec::new(),
                    });
                    nm + generated.len() - 1
                }),
            }
        };
        let fixed_nodes: Vec<usize> = m.fixed.iter().map(|f| resolve(f, &mut generated)).collect();
        for e in &m.elements {
            let el = e.map(|n| match n {
                Node::Fixed(i) => fixed_nodes[i as usize],
                Node::New(i) => new_nodes[i as usize],
            });
            if el[3] == el[2] {
                triangle_regions.insert(r.area);
            }
            elements_of[r.area].push(el);
        }
    }

    // Attributes of generated joints: diaphragm of the area, edge restraints.
    let joint_restraint = |p: usize| -> [bool; 6] { pool.joint[p].map_or([false; 6], |j| model.joints[joint_ids[j]].restraint) };
    for (wi, w) in works.iter().enumerate() {
        let corner_joints: Vec<&Joint> = w.corners.iter().filter_map(|&p| pool.joint[p]).map(|j| &model.joints[joint_ids[j]]).collect();
        let diaphragm = corner_joints.first().and_then(|j| j.diaphragm).filter(|d| corner_joints.iter().all(|j| j.diaphragm == Some(*d)));
        // Joint constraints of all corners (corners with local axes stay out
        // of all but Local constraints, and generated joints have none, so
        // only when no corner has them; welds tie by position instead).
        let constraints: Vec<ConstraintId> = if corner_joints.len() == w.corners.len() && corner_joints.iter().all(|j| j.rotation().is_none()) {
            corner_joints.first().map_or(Vec::new(), |first| {
                first
                    .constraints
                    .iter()
                    .copied()
                    .filter(|c| model.constraints.get(*c).is_some_and(|k| !matches!(k.kind, ConstraintKind::Weld { .. })))
                    .filter(|c| corner_joints.iter().all(|j| j.constraints.contains(c)))
                    .collect()
            })
        } else {
            Vec::new()
        };
        let nodes: HashSet<usize> = elements_of[wi].iter().flatten().copied().filter(|&n| n >= nm).collect();
        for &n in &nodes {
            let g = &mut generated[n - nm];
            if g.diaphragm.is_none() {
                g.diaphragm = diaphragm;
            }
            for &c in &constraints {
                if let Err(at) = g.constraints.binary_search(&c) {
                    g.constraints.insert(at, c);
                }
            }
            if w.mesh.restrain_edges {
                let nc = w.corners3.len();
                for k in 0..nc {
                    if on_segment(g.position, w.corners3[k], w.corners3[(k + 1) % nc], tol).is_some() || (w.arc_chord[k] && dist3(g.position, w.corners3[k]) <= tol) {
                        let (ra, rb) = (joint_restraint(w.edge_ends[k].0), joint_restraint(w.edge_ends[k].1));
                        for d in 0..6 {
                            g.restraint[d] |= ra[d] && rb[d];
                        }
                    }
                }
            }
        }
        if triangle_regions.contains(&wi) {
            out.warnings.push(
                Message::warning(format!("Area '{}': the mesh has some triangles", model.areas[w.id].name))
                    .object(ObjectRef::Area(w.id))
                    .cause("an edge has an odd number of segments (set by a neighbouring area or the element size) where an all-quadrilateral free mesh needs an even one")
                    .help("Usually harmless. For quadrilaterals only, choose an element size that divides the edges evenly (Assign › Area mesh…)."),
            );
        }
    }

    // 7. Edge constraints: generated joints on edges of unmeshed areas.
    let mut gen_grid = PointGrid::new((extent / (generated.len() as f64).cbrt().max(1.0)).max(100.0 * tol));
    for (k, g) in generated.iter().enumerate() {
        gen_grid.insert(k, g.position);
    }
    let mut constrained: HashSet<usize> = HashSet::new();
    for (aid, area) in model.areas.iter() {
        if !model.area_mesh(aid).method.is_none() || area.joints.iter().any(|j| !index.contains_key(j)) {
            continue;
        }
        let n = area.joints.len();
        for k in 0..n {
            let (ja, jb) = (index[&area.joints[k]], index[&area.joints[(k + 1) % n]]);
            let (a, b) = (positions[ja], positions[jb]);
            let lo = [a[0].min(b[0]) - tol, a[1].min(b[1]) - tol, a[2].min(b[2]) - tol];
            let hi = [a[0].max(b[0]) + tol, a[1].max(b[1]) + tol, a[2].max(b[2]) + tol];
            let mut hits = Vec::new();
            gen_grid.in_box(lo, hi, |g| {
                if let Some(t) = on_segment(generated[g].position, a, b, tol) {
                    hits.push((g, t));
                }
            });
            hits.sort_unstable_by_key(|h| h.0);
            for (g, t) in hits {
                if constrained.insert(g) {
                    out.constraints.push(EdgeConstraint { node: nm + g, a: ja, b: jb, t });
                }
            }
        }
    }

    // Public mesh and quality.
    let mut summary = MeshSummary { areas: works.len(), generated_joints: generated.len(), edge_constraints: out.constraints.len(), ..Default::default() };
    let node_id = |n: usize| if n < nm { MeshNodeId::Joint(joint_ids[n]) } else { MeshNodeId::Generated((n - nm) as u32) };
    let node_pos = |n: usize| if n < nm { positions[n] } else { generated[n - nm].position };
    for (wi, w) in works.iter().enumerate() {
        let els = &elements_of[wi];
        let mut local: HashMap<usize, u32> = HashMap::new();
        let mut order: Vec<usize> = Vec::new();
        for &n in els.iter().flatten() {
            local.entry(n).or_insert_with(|| {
                order.push(n);
                (order.len() - 1) as u32
            });
        }
        let elements: Vec<[u32; 4]> = els.iter().map(|e| e.map(|n| local[&n])).collect();
        let positions_l: Vec<P3> = order.iter().map(|&n| node_pos(n)).collect();
        let quality: Vec<_> = els
            .iter()
            .map(|e| {
                let k = if e[3] == e[2] { 3 } else { 4 };
                element_quality(&e[..k].iter().map(|&n| node_pos(n)).collect::<Vec<_>>())
            })
            .collect();
        for q in &quality {
            summary.bands[q.band() as usize] += 1;
        }
        summary.elements += els.len();
        summary.triangles += els.iter().filter(|e| e[3] == e[2]).count();
        let poor = quality.iter().filter(|q| q.band() >= crate::results::QualityBand::Poor).count();
        if poor > 0 {
            let worst = quality.iter().map(|q| q.aspect).fold(0.0, f64::max);
            out.warnings.push(
                Message::warning(format!(
                    "Area '{}': {poor} of {} mesh elements are of poor quality (largest aspect ratio {worst:.1})",
                    model.areas[w.id].name,
                    els.len()
                ))
                .object(ObjectRef::Area(w.id))
                .cause("a narrow strip between lines or joints inside the area, joints very close to an edge, or a very elongated area")
                .help("Show the elements with Display › Analysis mesh; move close joints or lines apart, or use a smaller element size (Assign › Area mesh…).")
                .open(Topic::AreaMesh),
            );
        }
        let mut ms = methods[wi].clone();
        ms.sort();
        ms.dedup();
        out.public.areas.insert(
            w.id,
            MeshedArea { nodes: order.iter().map(|&n| node_id(n)).collect(), positions: positions_l, elements, quality, method: ms.join(" + ") },
        );
        out.areas.insert(w.id, AreaElements { elements: els.clone() });
    }
    out.public.generated = generated.iter().map(|g| g.position).collect();
    out.public.generated_constraints =
        generated.iter().enumerate().filter(|(_, g)| !g.constraints.is_empty()).map(|(k, g)| (k as u32, g.constraints.clone())).collect();
    out.public.summary = summary;
    out.generated = generated;
    Ok(out)
}

/// Weights that share a value at point `p` of area `id` between its corner
/// joints (mean value coordinates in the area's plane).
pub(crate) fn corner_weights(model: &Model, id: AreaId, p: P3) -> Vec<(JointId, f64)> {
    let area = &model.areas[id];
    let pts: Vec<P3> = area.joints.iter().map(|&j| model.joints[j].position).collect();
    let Some(plane) = Plane::of_polygon(&pts) else {
        let w = 1.0 / area.joints.len() as f64;
        return area.joints.iter().map(|&j| (j, w)).collect();
    };
    let poly: Vec<P2> = pts.iter().map(|&q| plane.to2(q)).collect();
    let w = mean_value_weights(plane.to2(p), &poly);
    area.joints.iter().copied().zip(w).collect()
}

#[cfg(test)]
mod tests;
