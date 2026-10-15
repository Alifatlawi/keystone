//! Reinforced-concrete design driver: evaluates every output station of
//! every requested result source (both envelope sides) and reports required
//! reinforcement (beams) or the governing capacity ratio (columns).

use super::beam::{
    FlexureDesign, ShearDesign, TorsionDesign, design_flexure, design_shear, design_torsion_rect,
    torsion_threshold,
};
use super::column::{AxisInput, Magnification, magnify_nonsway};
use super::interaction::{CapacityRatio, ColumnSection, ColumnShape};
use super::params::{
    ColumnLayout, ColumnMode, ConcreteDesignParams, ConcreteDesignSettings, ConcreteMaterial,
    ConcreteMemberType, Confinement, PHI_SHEAR,
};
use crate::check::{CheckStatus, EnvelopeSide};
use keystone_core::{FrameId, MaterialKind, Model, ResultSource, SectionShape};
use keystone_solver::{AnalysisResults, FrameResult};
use serde::Serialize;
use std::f64::consts::PI;

/// Resolved member type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ConcreteMemberKind {
    Beam,
    Column,
}

/// A value together with the result source and envelope side it came from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Governed<T> {
    pub source: ResultSource,
    pub side: EnvelopeSide,
    pub value: T,
}

/// Where the governing requirement occurred.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConcreteGoverning {
    pub source: ResultSource,
    pub side: EnvelopeSide,
    /// Distance from joint i, m.
    pub station: f64,
    /// What governs ("P-M2-M3", "bottom flexure (+M3)", "shear V2", ...).
    pub item: String,
    /// Analysis forces [P, V2, V3, T, M2, M3] at the station.
    pub forces: [f64; 6],
    /// Design actions (Pu compression positive, Mu2, Mu3) after moment
    /// magnification (columns) or (Pu, 0, Mu3) for beams.
    pub design: [f64; 3],
}

/// Beam requirements at one station (envelope over all sources).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BeamStation {
    pub station: f64,
    /// Longitudinal steel at the top and bottom faces, m² (tension steel of
    /// one moment sign and compression steel of the other).
    pub as_top: f64,
    pub as_bottom: f64,
    /// Shear reinforcement Av/s (all legs), m²/m.
    pub av_s: f64,
    /// Design for +M3 (bottom in tension) with the largest required steel.
    pub positive: Option<Governed<FlexureDesign>>,
    /// Design for −M3 (top in tension) with the largest required steel.
    pub negative: Option<Governed<FlexureDesign>>,
    pub shear: Option<Governed<ShearDesign>>,
    pub torsion: Option<Governed<TorsionDesign>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BeamDesign {
    pub width: f64,
    pub depth: f64,
    /// Effective depths for +M3 (bottom steel) and −M3 (top steel), m.
    pub d_bottom: f64,
    pub d_top: f64,
    pub stations: Vec<BeamStation>,
    pub max_as_top: f64,
    pub max_as_bottom: f64,
    pub max_av_s: f64,
    /// Torsion exceeded the threshold somewhere (At/s, Al reported per station).
    pub torsion_required: bool,
    pub max_at_s: f64,
    pub max_al: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ColumnDesign {
    pub shape: ColumnShape,
    pub layout: ColumnLayout,
    pub mode: ColumnMode,
    pub confinement: Confinement,
    pub bar_count: usize,
    /// Area of one bar and of all bars (required in design mode), m².
    pub bar_area: f64,
    pub as_total: f64,
    pub rho: f64,
    /// Governing capacity ratio (radial method, magnified moments).
    pub ratio: f64,
    /// Strength reduction factor at the governing capacity point (the
    /// compression-controlled value where the φPn,max cut-off governs).
    pub phi: f64,
    /// Ratio evaluation at the governing demand.
    pub capacity: Option<CapacityRatio>,
    pub po: f64,
    pub phi_pn_max: f64,
    pub phi_pnt: f64,
    /// Slenderness about local 3 and local 2 for the governing demand's source.
    pub slenderness: Vec<Magnification>,
    /// Largest k·ℓu/r over both axes.
    pub klu_r_max: f64,
    pub shear_2: Option<Governed<ShearDesign>>,
    pub shear_3: Option<Governed<ShearDesign>>,
    pub torsion_required: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConcreteDesign {
    pub frame: FrameId,
    pub frame_name: String,
    pub section_name: String,
    pub length: f64,
    pub kind: Option<ConcreteMemberKind>,
    pub status: CheckStatus,
    /// Column capacity ratio; `None` for beams (see the required areas).
    pub ratio: Option<f64>,
    pub governing: Option<ConcreteGoverning>,
    pub material: Option<ConcreteMaterial>,
    pub beam: Option<BeamDesign>,
    pub column: Option<ColumnDesign>,
    pub notes: Vec<String>,
    /// Calculation record at the governing point (for check sheets and reports).
    pub trace: Option<crate::trace::CheckTrace>,
}

impl ConcreteDesign {
    fn empty(model: &Model, frame: FrameId) -> Self {
        let f = model.frames.get(frame);
        Self {
            frame,
            frame_name: f.map(|f| f.name.clone()).unwrap_or_default(),
            section_name: f
                .and_then(|f| model.sections.get(f.section))
                .map(|s| s.name.clone())
                .unwrap_or_default(),
            length: if f.is_some() {
                model.frame_length(frame)
            } else {
                0.0
            },
            kind: None,
            status: CheckStatus::NoResults,
            ratio: None,
            governing: None,
            material: None,
            beam: None,
            column: None,
            notes: Vec::new(),
            trace: None,
        }
    }

    fn unsupported(mut self, reason: impl Into<String>) -> Self {
        self.status = CheckStatus::NotSupported(reason.into());
        self
    }

    pub fn passes(&self) -> bool {
        self.status == CheckStatus::Pass
    }
}

type SideResult<'a> = (ResultSource, EnvelopeSide, &'a FrameResult);

/// Both envelope sides of every source that has results for the frame.
fn gather<'a>(
    model: &Model,
    frame: FrameId,
    results: &'a AnalysisResults,
    combos: &[ResultSource],
    notes: &mut Vec<String>,
) -> Vec<SideResult<'a>> {
    let mut out = Vec::new();
    for &source in combos {
        let Some((max, min)) = results.envelope(source) else {
            notes.push(format!(
                "{}: no static or envelope results",
                model.source_name(source)
            ));
            continue;
        };
        if std::ptr::eq(max, min) {
            if let Some(r) = max.frames.get(&frame) {
                out.push((source, EnvelopeSide::Max, r));
            }
        } else {
            for (side, r) in [(EnvelopeSide::Max, max), (EnvelopeSide::Min, min)] {
                if let Some(fr) = r.frames.get(&frame) {
                    out.push((source, side, fr));
                }
            }
        }
    }
    out
}

/// Member type of a frame: `Auto` makes vertical members (horizontal
/// projection below 0.1 % of the length, as for the local axes) columns.
pub fn resolve_kind(model: &Model, frame: FrameId, kind: ConcreteMemberType) -> ConcreteMemberKind {
    match kind {
        ConcreteMemberType::Beam => ConcreteMemberKind::Beam,
        ConcreteMemberType::Column => ConcreteMemberKind::Column,
        ConcreteMemberType::Auto => {
            let (a, b) = model.frame_endpoints(frame);
            let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            let horizontal = (d[0] * d[0] + d[1] * d[1]).sqrt();
            if len > 0.0 && horizontal < 1.0e-3 * len {
                ConcreteMemberKind::Column
            } else {
                ConcreteMemberKind::Beam
            }
        }
    }
}

/// Designs one concrete frame for the given result sources.
pub fn design_frame(
    model: &Model,
    frame_id: FrameId,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &ConcreteDesignParams,
) -> ConcreteDesign {
    let mut out = ConcreteDesign::empty(model, frame_id);
    let Some(frame) = model.frames.get(frame_id) else {
        return out.unsupported("frame does not exist");
    };
    if let Err(e) = params.validate() {
        return out.unsupported(format!("invalid design parameters: {e}"));
    }
    let Some(section) = model.sections.get(frame.section) else {
        return out.unsupported("frame section is missing");
    };
    let Some(material) = model.materials.get(section.material) else {
        return out.unsupported("section material is missing");
    };
    if material.kind != MaterialKind::Concrete {
        return out.unsupported(format!("material '{}' is not concrete", material.name));
    }
    if !(material.fc > 0.0) {
        return out.unsupported(format!(
            "material '{}' has no specified compressive strength f'c",
            material.name
        ));
    }
    let mat = ConcreteMaterial::new(
        material.fc,
        material.e,
        params.fy,
        params.fyt,
        params.lambda,
    );
    out.material = Some(mat);
    let kind = resolve_kind(model, frame_id, params.member_type);
    out.kind = Some(kind);
    if material.fc > 0.0 && material.fc / 1.0e6 < 17.0 {
        out.notes
            .push("f'c below 17 MPa, the minimum of 19.2.1.1".into());
    }
    let shape = section.shape.clone();
    match kind {
        ConcreteMemberKind::Beam => design_beam(model, out, &shape, results, combos, params, &mat),
        ConcreteMemberKind::Column => {
            design_column(model, out, &shape, results, combos, params, &mat)
        }
    }
}

/// Designs every frame whose section material is concrete. Shapes outside
/// the implemented scope are returned with a `NotSupported` status.
pub fn design_model(
    model: &Model,
    results: &AnalysisResults,
    combos: &[ResultSource],
    settings: &ConcreteDesignSettings,
) -> Vec<ConcreteDesign> {
    model
        .frames
        .iter()
        .filter(|(_, f)| {
            model
                .sections
                .get(f.section)
                .and_then(|s| model.materials.get(s.material))
                .is_some_and(|m| m.kind == MaterialKind::Concrete)
        })
        .map(|(id, _)| design_frame(model, id, results, combos, settings.params_for(id)))
        .collect()
}

fn keep_larger<T>(slot: &mut Option<Governed<T>>, new: Governed<T>, key: impl Fn(&T) -> f64) {
    if slot
        .as_ref()
        .is_none_or(|g| key(&new.value) > key(&g.value))
    {
        *slot = Some(new);
    }
}

fn design_beam(
    model: &Model,
    mut out: ConcreteDesign,
    shape: &SectionShape,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &ConcreteDesignParams,
    mat: &ConcreteMaterial,
) -> ConcreteDesign {
    let SectionShape::Rectangle { depth: h, width: b } = *shape else {
        return out.unsupported(format!(
            "ACI beam design supports rectangular sections only (section is {})",
            shape.kind_label()
        ));
    };
    let d_bottom = h - params.cover_bottom;
    let d_top = h - params.cover_top;
    if params.cover_top + params.cover_bottom >= h || 2.0 * params.cover_side >= b {
        return out.unsupported("covers leave no room for the reinforcement");
    }
    // Closed-stirrup centreline: bar centre minus half a bar and half a stirrup.
    let inset = |cover: f64| {
        let v = cover - 0.5 * (params.bar_diameter + params.stirrup_diameter);
        if v > 0.0 { v } else { cover }
    };
    let x1 = b - 2.0 * inset(params.cover_side);
    let y1 = h - inset(params.cover_top) - inset(params.cover_bottom);
    let ag = b * h;
    let sides = gather(model, out.frame, results, combos, &mut out.notes);
    if sides.is_empty() {
        out.status = CheckStatus::NoResults;
        return out;
    }
    let n_st = sides.iter().map(|s| s.2.stations.len()).min().unwrap_or(0);
    let stations_x = &sides[0].2.stations;
    let mut stations = Vec::with_capacity(n_st);
    let mut failure: Option<(String, ConcreteGoverning)> = None;
    let (mut max_m2, mut max_m3, mut max_v3, mut max_p) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for i in 0..n_st {
        let x = stations_x[i];
        let mut st = BeamStation {
            station: x,
            as_top: 0.0,
            as_bottom: 0.0,
            av_s: 0.0,
            positive: None,
            negative: None,
            shear: None,
            torsion: None,
        };
        for &(source, side, fr) in &sides {
            let f = fr.forces[i];
            let (p, v2, t, m3) = (f[0], f[1], f[3], f[5]);
            max_m2 = max_m2.max(f[4].abs());
            max_v3 = max_v3.max(f[2].abs());
            max_m3 = max_m3.max(m3.abs());
            max_p = max_p.max(p.abs());
            let nu = -p;
            let mut fail = |msg: &Option<String>, item: &str, design: [f64; 3]| {
                if let (Some(m), None) = (msg, &failure) {
                    failure = Some((
                        m.clone(),
                        ConcreteGoverning {
                            source,
                            side,
                            station: x,
                            item: item.to_string(),
                            forces: f,
                            design,
                        },
                    ));
                }
            };
            if m3 > 0.0 {
                let fd = design_flexure(
                    b,
                    d_bottom,
                    params.cover_top,
                    m3,
                    mat,
                    params.four_thirds_rule,
                    params.beam_rho_max,
                );
                fail(&fd.failure, "bottom flexure (+M3)", [nu, 0.0, m3]);
                keep_larger(
                    &mut st.positive,
                    Governed {
                        source,
                        side,
                        value: fd,
                    },
                    |d| d.as_required,
                );
            } else if m3 < 0.0 {
                let fd = design_flexure(
                    b,
                    d_top,
                    params.cover_bottom,
                    m3,
                    mat,
                    params.four_thirds_rule,
                    params.beam_rho_max,
                );
                fail(&fd.failure, "top flexure (−M3)", [nu, 0.0, m3]);
                keep_larger(
                    &mut st.negative,
                    Governed {
                        source,
                        side,
                        value: fd,
                    },
                    |d| d.as_required,
                );
            }
            let sd = design_shear(v2, nu, ag, b, d_bottom.min(d_top), mat);
            fail(&sd.failure, "shear V2", [nu, 0.0, m3]);
            let td = design_torsion_rect(t, b, h, x1, y1, nu, &sd, mat);
            fail(&td.failure, "shear + torsion", [nu, 0.0, m3]);
            keep_larger(
                &mut st.shear,
                Governed {
                    source,
                    side,
                    value: sd,
                },
                |d| d.av_s_required + 1e-12 * d.vu,
            );
            keep_larger(
                &mut st.torsion,
                Governed {
                    source,
                    side,
                    value: td,
                },
                |d| d.tu,
            );
        }
        let pos = st.positive.as_ref().map(|g| &g.value);
        let neg = st.negative.as_ref().map(|g| &g.value);
        st.as_bottom = pos
            .map_or(0.0, |d| d.as_required)
            .max(neg.map_or(0.0, |d| d.as_compression));
        st.as_top = neg
            .map_or(0.0, |d| d.as_required)
            .max(pos.map_or(0.0, |d| d.as_compression));
        st.av_s = st.shear.as_ref().map_or(0.0, |g| g.value.av_s_required);
        stations.push(st);
    }
    let fold = |f: &dyn Fn(&BeamStation) -> f64| stations.iter().map(f).fold(0.0, f64::max);
    let tors = |st: &BeamStation| st.torsion.as_ref().map(|g| g.value.clone());
    let torsion_required = stations.iter().any(|s| tors(s).is_some_and(|t| t.required));
    let beam = BeamDesign {
        width: b,
        depth: h,
        d_bottom,
        d_top,
        max_as_top: fold(&|s| s.as_top),
        max_as_bottom: fold(&|s| s.as_bottom),
        max_av_s: fold(&|s| s.av_s),
        torsion_required,
        max_at_s: fold(&|s| tors(s).map_or(0.0, |t| t.at_s)),
        max_al: fold(&|s| tors(s).map_or(0.0, |t| t.al)),
        stations,
    };
    if torsion_required {
        out.notes.push(
            "torsion design required (Tu ≥ φTth, 22.7.4.1): closed stirrups At/s and \
             longitudinal Al are reported in addition to Av/s and the flexural steel"
                .into(),
        );
    }
    if max_m2 > 1e-3 * max_m3.max(1.0) || max_v3 > 0.0 {
        out.notes.push(format!(
            "minor-axis actions are not designed for beams (max |M2| = {:.1} kN·m, max |V3| = {:.1} kN)",
            max_m2 / 1e3,
            max_v3 / 1e3
        ));
    }
    if max_p > 0.10 * mat.fc * ag {
        out.notes.push(format!(
            "axial force up to {:.0} kN exceeds 0.10·f'c·Ag = {:.0} kN; flexure is designed \
             ignoring axial force — consider designing the member as a column",
            max_p / 1e3,
            0.10 * mat.fc * ag / 1e3
        ));
    }
    if let Some((msg, g)) = failure {
        out.notes.push(msg);
        out.governing = Some(g);
        out.status = CheckStatus::Overstressed;
    } else {
        out.status = CheckStatus::Pass;
        // Governing: the station needing the most longitudinal steel.
        let best = beam
            .stations
            .iter()
            .flat_map(|s| {
                [
                    (
                        s.as_bottom,
                        s.positive.as_ref(),
                        "bottom flexure (+M3)",
                        s.station,
                    ),
                    (
                        s.as_top,
                        s.negative.as_ref(),
                        "top flexure (−M3)",
                        s.station,
                    ),
                ]
            })
            .filter(|(_, g, _, _)| g.is_some())
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, Some(g), item, x)) = best {
            let forces = sides
                .iter()
                .find(|s| s.0 == g.source && s.1 == g.side)
                .and_then(|s| {
                    s.2.stations
                        .iter()
                        .position(|&sx| sx == x)
                        .map(|k| s.2.forces[k])
                })
                .unwrap_or([0.0; 6]);
            out.governing = Some(ConcreteGoverning {
                source: g.source,
                side: g.side,
                station: x,
                item: item.to_string(),
                forces,
                design: [-forces[0], 0.0, forces[5]],
            });
        }
    }
    out.beam = Some(beam);
    out
}

/// Default bar layout: bars at no more than ~150 mm centres.
fn default_layout(shape: &ColumnShape, cover: f64) -> ColumnLayout {
    let spacing = 0.15;
    match *shape {
        ColumnShape::Rectangle { h, b } => {
            let count = |dim: f64| (((dim - 2.0 * cover) / spacing).ceil() as usize + 1).max(2);
            ColumnLayout::Rectangular {
                bars_along_3: count(b),
                bars_along_2: count(h),
            }
        }
        ColumnShape::Circle { d } => ColumnLayout::Circular {
            bars: ((PI * (d - 2.0 * cover) / spacing).ceil() as usize).max(6),
        },
    }
}

struct ColumnDemand {
    source: ResultSource,
    side: EnvelopeSide,
    station: f64,
    forces: [f64; 6],
    /// Pu (compression +), Mu2, Mu3 after magnification.
    design: [f64; 3],
    slenderness: Vec<Magnification>,
}

fn design_column(
    model: &Model,
    mut out: ConcreteDesign,
    shape: &SectionShape,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &ConcreteDesignParams,
    mat: &ConcreteMaterial,
) -> ConcreteDesign {
    let cover = params.cover_side;
    let col_shape = match *shape {
        SectionShape::Rectangle { depth, width } => ColumnShape::Rectangle { h: depth, b: width },
        SectionShape::Circle { diameter } => ColumnShape::Circle { d: diameter },
        _ => {
            return out.unsupported(format!(
                "ACI column design supports rectangular and circular sections only (section is {})",
                shape.kind_label()
            ));
        }
    };
    let min_dim = match col_shape {
        ColumnShape::Rectangle { h, b } => h.min(b),
        ColumnShape::Circle { d } => d,
    };
    if 2.0 * cover >= min_dim {
        return out.unsupported("cover leaves no room for the reinforcement");
    }
    let layout = params
        .column_layout
        .unwrap_or_else(|| default_layout(&col_shape, cover));
    let one_bar = PI * params.bar_diameter.powi(2) / 4.0;
    let section = match (col_shape, layout) {
        (
            ColumnShape::Rectangle { h, b },
            ColumnLayout::Rectangular {
                bars_along_3,
                bars_along_2,
            },
        ) => ColumnSection::rectangular(
            h,
            b,
            cover,
            bars_along_3,
            bars_along_2,
            one_bar,
            *mat,
            params.confinement,
        ),
        (ColumnShape::Circle { d }, ColumnLayout::Circular { bars }) => {
            ColumnSection::circular(d, cover, bars, one_bar, *mat, params.confinement)
        }
        _ => return out.unsupported("the column bar layout does not match the section shape"),
    };
    let ag = section.gross_area();
    let props = shape.properties();
    let sides = gather(model, out.frame, results, combos, &mut out.notes);
    if sides.is_empty() {
        out.status = CheckStatus::NoResults;
        return out;
    }

    // Slenderness and design actions.
    let length = out.length;
    let (dim2, dim3) = match col_shape {
        ColumnShape::Rectangle { h, b } => (h, b),
        ColumnShape::Circle { d } => (d, d),
    };
    let axis3 = AxisInput {
        axis: "M3",
        klu: params.k33 * params.unsupported_ratio_33 * length,
        ig: props.i33,
        ag,
        h: dim2,
        ec: mat.ec,
        beta_dns: params.beta_dns,
    };
    let axis2 = AxisInput {
        axis: "M2",
        klu: params.k22 * params.unsupported_ratio_22 * length,
        ig: props.i22,
        ag,
        h: dim3,
        ec: mat.ec,
        beta_dns: params.beta_dns,
    };
    let mut demands = Vec::new();
    let mut unstable: Option<ConcreteGoverning> = None;
    let mut klu_r_max = 0.0f64;
    for &(source, side, fr) in &sides {
        let n = fr.forces.len();
        if n == 0 {
            continue;
        }
        let pu = fr
            .forces
            .iter()
            .map(|f| -f[0])
            .fold(f64::NEG_INFINITY, f64::max);
        let transverse = |k: usize| {
            let vmax = fr.forces.iter().map(|f| f[k].abs()).fold(0.0, f64::max);
            vmax > 0.0 && (fr.forces[0][k] - fr.forces[n - 1][k]).abs() > 1e-3 * vmax
        };
        let (first, last) = (fr.forces[0], fr.forces[n - 1]);
        let mags = if params.sway {
            Vec::new()
        } else {
            vec![
                magnify_nonsway(&axis3, pu, first[5], last[5], transverse(1)),
                magnify_nonsway(&axis2, pu, first[4], last[4], transverse(2)),
            ]
        };
        klu_r_max = klu_r_max
            .max(axis3.klu / (axis3.ig / ag).sqrt())
            .max(axis2.klu / (axis2.ig / ag).sqrt());
        for (&x, f) in fr.stations.iter().zip(&fr.forces) {
            let mut design = [-f[0], f[4], f[5]];
            for (mag, (slot, end)) in mags.iter().zip([(2usize, 5usize), (1, 4)]) {
                if !mag.slender {
                    continue;
                }
                let Some(_) = mag.delta else {
                    if unstable.is_none() {
                        unstable = Some(ConcreteGoverning {
                            source,
                            side,
                            station: x,
                            item: format!("moment magnification ({}): Pu ≥ 0.75·Pc", mag.axis),
                            forces: *f,
                            design,
                        });
                    }
                    continue;
                };
                // Sign of the station moment, else of the larger end moment.
                let m = design[slot];
                let reference = if m != 0.0 {
                    m
                } else if first[end].abs() >= last[end].abs() {
                    first[end]
                } else {
                    last[end]
                };
                let sign = if reference < 0.0 { -1.0 } else { 1.0 };
                design[slot] = sign * m.abs().max(mag.mc);
            }
            demands.push(ColumnDemand {
                source,
                side,
                station: x,
                forces: *f,
                design,
                slenderness: mags.clone(),
            });
        }
    }

    // Capacity ratio for a given bar area.
    let evaluate = |sec: &ColumnSection| {
        let surface = sec.surface();
        let mut best: Option<(f64, usize, CapacityRatio)> = None;
        for (k, d) in demands.iter().enumerate() {
            let r = surface.ratio(d.design[0], d.design[1], d.design[2]);
            if best.as_ref().is_none_or(|b| r.ratio > b.0) {
                best = Some((r.ratio, k, r));
            }
        }
        best
    };
    let n_bars = section.bars.len();
    let (final_section, best) = match params.column_mode {
        ColumnMode::Check => {
            let rho = section.steel_ratio();
            if !(0.01 - 1e-12..=0.08 + 1e-12).contains(&rho) {
                out.notes.push(format!(
                    "steel ratio {:.2} % is outside the 1 %–8 % range of 10.6.1.1",
                    100.0 * rho
                ));
            }
            let best = evaluate(&section);
            (section, best)
        }
        ColumnMode::Design => {
            let with_rho = |rho: f64| section.with_bar_area(rho * ag / n_bars as f64);
            let lo_sec = with_rho(0.01);
            let lo = evaluate(&lo_sec);
            if lo.as_ref().is_none_or(|b| b.0 <= 1.0) {
                (lo_sec, lo)
            } else {
                let hi_sec = with_rho(0.08);
                let hi = evaluate(&hi_sec);
                if hi.as_ref().is_some_and(|b| b.0 > 1.0) {
                    out.notes
                        .push("8 % longitudinal steel (10.6.1.1 maximum) is not sufficient".into());
                    (hi_sec, hi)
                } else {
                    let (mut a, mut b) = (0.01, 0.08);
                    let mut best = (hi_sec, hi);
                    while b - a > 1.0e-5 {
                        let mid = 0.5 * (a + b);
                        let sec = with_rho(mid);
                        let r = evaluate(&sec);
                        if r.as_ref().is_none_or(|x| x.0 <= 1.0) {
                            b = mid;
                            best = (sec, r);
                        } else {
                            a = mid;
                        }
                    }
                    best
                }
            }
        }
    };

    // Shear (22.5) with the axial force, about both axes.
    let (bw2, d2, bw3, d3) = match col_shape {
        ColumnShape::Rectangle { h, b } => (b, h - cover, h, b - cover),
        // 22.5.2.2: circular sections use bw = D and d = 0.8·D.
        ColumnShape::Circle { d } => (d, 0.8 * d, d, 0.8 * d),
    };
    let (acp, pcp) = match col_shape {
        ColumnShape::Rectangle { h, b } => (h * b, 2.0 * (h + b)),
        ColumnShape::Circle { d } => (PI * d * d / 4.0, PI * d),
    };
    let mut shear_2: Option<Governed<ShearDesign>> = None;
    let mut shear_3: Option<Governed<ShearDesign>> = None;
    let mut shear_failure: Option<(String, ConcreteGoverning)> = None;
    let mut torsion_required = false;
    for &(source, side, fr) in &sides {
        for (&x, f) in fr.stations.iter().zip(&fr.forces) {
            let nu = -f[0];
            for (v, bw, d, slot, item) in [
                (f[1], bw2, d2, &mut shear_2, "shear V2"),
                (f[2], bw3, d3, &mut shear_3, "shear V3"),
            ] {
                let sd = design_shear(v, nu, ag, bw, d, mat);
                if let (Some(m), None) = (&sd.failure, &shear_failure) {
                    shear_failure = Some((
                        m.clone(),
                        ConcreteGoverning {
                            source,
                            side,
                            station: x,
                            item: item.into(),
                            forces: *f,
                            design: [nu, f[4], f[5]],
                        },
                    ));
                }
                keep_larger(
                    slot,
                    Governed {
                        source,
                        side,
                        value: sd,
                    },
                    |d| d.av_s_required + 1e-12 * d.vu,
                );
            }
            let tth = torsion_threshold(acp, pcp, nu, ag, mat);
            if f[3].abs() >= PHI_SHEAR * tth && f[3] != 0.0 {
                torsion_required = true;
            }
        }
    }
    if torsion_required {
        out.notes.push(
            "torsion design required (Tu ≥ φTth, 22.7.4.1); torsion reinforcement is not \
             designed for columns"
                .into(),
        );
    }
    if params.sway {
        let limit = 22.0;
        if klu_r_max > limit {
            out.notes.push(format!(
                "sway column: k·ℓu/r = {klu_r_max:.1} exceeds 22 (6.2.5.1 (a)); slenderness \
                 effects must come from a second-order (P-Delta) analysis — sway moment \
                 magnification (6.6.4.6) is not implemented"
            ));
        }
    } else if demands
        .iter()
        .any(|d| d.slenderness.iter().any(|m| m.slender))
    {
        out.notes.push(
            "slender column (k·ℓu/r above 34 + 12·M1/M2 ≤ 40): non-sway moments magnified \
             per 6.6.4.5"
                .into(),
        );
    }
    if klu_r_max > 100.0 {
        out.notes.push(format!(
            "k·ℓu/r = {klu_r_max:.1} exceeds 100: an elastic second-order analysis is required (6.2.6)"
        ));
    }

    let mut col = ColumnDesign {
        shape: col_shape,
        layout,
        mode: params.column_mode,
        confinement: params.confinement,
        bar_count: n_bars,
        bar_area: final_section.bar_area,
        as_total: final_section.steel_area(),
        rho: final_section.steel_ratio(),
        ratio: 0.0,
        phi: params.confinement.phi_compression(),
        capacity: None,
        po: final_section.po(),
        phi_pn_max: final_section.phi_pn_max(),
        phi_pnt: final_section.phi_pnt(),
        slenderness: Vec::new(),
        klu_r_max,
        shear_2,
        shear_3,
        torsion_required,
    };
    let mut overstressed = false;
    if let Some((ratio, k, cap)) = best {
        let d = &demands[k];
        col.ratio = ratio;
        col.capacity = Some(cap);
        if let Some(p) = cap.point {
            col.phi = p.phi;
        }
        col.slenderness = d.slenderness.clone();
        out.ratio = Some(ratio);
        overstressed |= ratio > 1.0;
        out.governing = Some(ConcreteGoverning {
            source: d.source,
            side: d.side,
            station: d.station,
            item: if cap.axial_limit {
                "axial limit φPn,max (22.4.2.1)".into()
            } else {
                "P-M2-M3 interaction".into()
            },
            forces: d.forces,
            design: d.design,
        });
    }
    if let Some(g) = unstable {
        out.notes.push(format!(
            "{}: the column is unstable under the factored load (6.6.4.5.2)",
            g.item
        ));
        out.governing = Some(g);
        out.ratio = Some(f64::INFINITY);
        col.ratio = f64::INFINITY;
        overstressed = true;
    } else if let Some((msg, g)) = shear_failure {
        out.notes.push(msg);
        if !overstressed {
            out.governing = Some(g);
        }
        overstressed = true;
    }
    out.status = if overstressed {
        CheckStatus::Overstressed
    } else {
        CheckStatus::Pass
    };
    out.column = Some(col);
    out
}
