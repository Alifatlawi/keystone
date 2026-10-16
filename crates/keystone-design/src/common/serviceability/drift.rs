//! Storey drift.
//!
//! The column lines and their drift statistics are the storey results' own
//! ([`keystone_solver::post::storeys`]), so the check and the storey results
//! report the same drifts; the check amplifies them for its criterion.

use crate::common::status::{CheckStatus, EnvelopeSide};
use crate::common::trace::{CheckTrace, Comparison, TraceUnit};
use keystone_core::{JointId, Model, ResultSource};
use keystone_solver::AnalysisResults;
use keystone_solver::post::storeys::{column_lines, drift_stats};
use serde::Serialize;

use super::result_sides;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum DriftCriterion {
    /// Service-level wind: drift ratio <= 1/`limit_divisor` (default 400), unamplified.
    Wind { limit_divisor: f64 },
    /// Seismic: amplified drift Cd·Δe/Ie divided by h <= `allowable_ratio` (e.g. 0.020).
    Seismic { cd: f64, ie: f64, allowable_ratio: f64 },
}

impl DriftCriterion {
    fn amplification(self) -> f64 {
        match self {
            Self::Wind { .. } => 1.0,
            Self::Seismic { cd, ie, .. } => cd / ie,
        }
    }

    /// Allowable drift ratio Δ/h.
    pub fn limit_ratio(self) -> f64 {
        match self {
            Self::Wind { limit_divisor } => 1.0 / limit_divisor,
            Self::Seismic { allowable_ratio, .. } => allowable_ratio,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DriftParams {
    pub criterion: DriftCriterion,
    /// Explicit storey level elevations (m). When `None` the levels are the
    /// model's storeys (their elevations and the bottom of the lowest) when it
    /// has any; otherwise they come from diaphragms (plus the lowest joint
    /// level) or, without diaphragms, from the grid Z lines that have joints.
    pub levels: Option<Vec<f64>>,
    /// Elevation and plan matching tolerance (m); default from the model size.
    pub tolerance: Option<f64>,
}

impl DriftParams {
    pub fn wind() -> Self {
        Self { criterion: DriftCriterion::Wind { limit_divisor: 400.0 }, levels: None, tolerance: None }
    }

    pub fn seismic(cd: f64, ie: f64, allowable_ratio: f64) -> Self {
        Self { criterion: DriftCriterion::Seismic { cd, ie, allowable_ratio }, levels: None, tolerance: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum TorsionalIrregularity {
    None,
    /// Max/average drift ratio above 1.2.
    Type1a,
    /// Max/average drift ratio above 1.4 (extreme).
    Type1b,
}

impl TorsionalIrregularity {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Type1a => "1a (>1.2)",
            Self::Type1b => "1b (>1.4)",
        }
    }
}

/// Drift of one storey in one global direction (X or Y).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DirectionDrift {
    /// Largest |Δ| over the column lines, amplified for the criterion, m.
    pub max_drift: f64,
    /// Smallest |Δ|, amplified, m.
    pub min_drift: f64,
    /// Mean |Δ| over the column lines, amplified, m.
    pub avg_drift: f64,
    /// Drift ratio max Δ / h.
    pub drift_ratio: f64,
    /// Max |Δ| over the average of the extreme |Δ| values, (max+min)/2.
    pub torsion_ratio: f64,
    pub irregularity: TorsionalIrregularity,
    /// Number of column lines compared.
    pub lines: usize,
    /// Governing joint pair (lower, upper) and their elastic displacements.
    pub lower_joint: Option<JointId>,
    pub upper_joint: Option<JointId>,
    pub lower_name: String,
    pub upper_name: String,
    pub lower_disp: f64,
    pub upper_disp: f64,
    /// drift_ratio / allowable ratio.
    pub utilisation: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoreyDrift {
    pub name: String,
    pub z_bottom: f64,
    pub z_top: f64,
    pub height: f64,
    pub source: ResultSource,
    pub source_name: String,
    pub side: EnvelopeSide,
    pub x: Option<DirectionDrift>,
    pub y: Option<DirectionDrift>,
    pub status: CheckStatus,
    /// Larger utilisation of X and Y.
    pub ratio: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DriftCheck {
    pub criterion: DriftCriterion,
    /// Allowable drift ratio.
    pub limit_ratio: f64,
    pub levels: Vec<f64>,
    pub storeys: Vec<StoreyDrift>,
    /// Index into `storeys` of the highest utilisation.
    pub governing: Option<usize>,
    pub trace: Option<CheckTrace>,
    pub notes: Vec<String>,
}

fn cluster(mut z: Vec<f64>, tol: f64) -> Vec<f64> {
    z.sort_by(f64::total_cmp);
    let mut out: Vec<(f64, usize)> = Vec::new();
    for v in z {
        match out.last_mut() {
            Some((m, n)) if (v - *m / *n as f64).abs() <= tol => {
                *m += v;
                *n += 1;
            }
            _ => out.push((v, 1)),
        }
    }
    out.into_iter().map(|(m, n)| m / n as f64).collect()
}

/// Storey level elevations of a model, ascending.
pub fn storey_levels(model: &Model, params: &DriftParams) -> Vec<f64> {
    let tol = params.tolerance.unwrap_or_else(|| model.merge_tolerance());
    if let Some(l) = &params.levels {
        let mut l = l.clone();
        l.sort_by(f64::total_cmp);
        l.dedup_by(|a, b| (*a - *b).abs() <= tol);
        return l;
    }
    if let Some(base) = model.storey_base() {
        let mut l = vec![base];
        l.extend(model.storey_elevations());
        l.sort_by(f64::total_cmp);
        l.dedup_by(|a, b| (*a - *b).abs() <= tol);
        return l;
    }
    let all: Vec<f64> = model.joints.iter().map(|(_, j)| j.position[2]).collect();
    let Some(lowest) = all.iter().copied().reduce(f64::min) else { return Vec::new() };
    let dia: Vec<f64> = model.joints.iter().filter(|(_, j)| j.diaphragm.is_some()).map(|(_, j)| j.position[2]).collect();
    if !dia.is_empty() {
        let mut z = dia;
        z.push(lowest);
        return cluster(z, tol);
    }
    let grid: Vec<f64> = model.grid.z.iter().copied().filter(|&g| all.iter().any(|&z| (z - g).abs() <= tol)).collect();
    if grid.len() >= 2 { cluster(grid, tol) } else { cluster(all, tol) }
}

/// Name of the storey whose top is level `k` (`k >= 1`): the model storey
/// at that elevation, else "Storey k".
fn storey_name(model: &Model, levels: &[f64], k: usize, tol: f64) -> String {
    model
        .storeys
        .values()
        .find(|s| (s.elevation - levels[k]).abs() <= tol && (s.bottom() - levels[k - 1]).abs() <= tol)
        .map_or_else(|| format!("Storey {k}"), |s| s.name.clone())
}

/// Computes storey drifts for every source and envelope side.
pub fn check_storey_drift(model: &Model, results: &AnalysisResults, sources: &[ResultSource], params: &DriftParams) -> DriftCheck {
    let tol = params.tolerance.unwrap_or_else(|| model.merge_tolerance());
    let levels = storey_levels(model, params);
    let limit_ratio = params.criterion.limit_ratio();
    let amp = params.criterion.amplification();
    let mut out = DriftCheck {
        criterion: params.criterion,
        limit_ratio,
        levels: levels.clone(),
        storeys: Vec::new(),
        governing: None,
        trace: None,
        notes: Vec::new(),
    };
    let valid = match params.criterion {
        DriftCriterion::Wind { limit_divisor } => limit_divisor > 0.0,
        DriftCriterion::Seismic { cd, ie, allowable_ratio } => cd > 0.0 && ie > 0.0 && allowable_ratio > 0.0,
    };
    if !valid {
        out.notes.push("invalid drift criterion: all factors must be positive".into());
        return out;
    }
    if levels.len() < 2 {
        out.notes.push("fewer than two storey levels found".into());
        return out;
    }
    for k in 1..levels.len() {
        let pairs: Vec<(JointId, JointId)> = column_lines(model, levels[k - 1], levels[k], tol);
        if pairs.is_empty() {
            out.notes.push(format!("storey {k}: no column lines connect level {:.3} to {:.3}", levels[k - 1], levels[k]));
            continue;
        }
        let h = levels[k] - levels[k - 1];
        for &source in sources {
            let sides = result_sides(results, source);
            if sides.is_empty() {
                out.notes.push(format!("{}: no static or envelope results", model.source_name(source)));
                continue;
            }
            for (side, res) in sides {
                let dir = |d: usize| -> Option<DirectionDrift> {
                    let st = drift_stats(res, &pairs, d, h)?;
                    let (gl, gu) = st.governing;
                    let (glo, gup) = (res.displacements[&gl][d], res.displacements[&gu][d]);
                    let (max, torsion) = (st.max, st.max_over_avg);
                    let ratio = amp * max / h;
                    Some(DirectionDrift {
                        max_drift: amp * max,
                        min_drift: amp * st.min,
                        avg_drift: amp * st.mean,
                        drift_ratio: ratio,
                        torsion_ratio: torsion,
                        irregularity: if torsion > 1.4 {
                            TorsionalIrregularity::Type1b
                        } else if torsion > 1.2 {
                            TorsionalIrregularity::Type1a
                        } else {
                            TorsionalIrregularity::None
                        },
                        lines: st.lines,
                        lower_joint: Some(gl),
                        upper_joint: Some(gu),
                        lower_name: model.joints.name_of(gl).to_string(),
                        upper_name: model.joints.name_of(gu).to_string(),
                        lower_disp: glo,
                        upper_disp: gup,
                        utilisation: ratio / limit_ratio,
                    })
                };
                let (x, y) = (dir(0), dir(1));
                let ratio = [&x, &y].iter().filter_map(|d| d.as_ref()).map(|d| d.utilisation).fold(0.0, f64::max);
                out.storeys.push(StoreyDrift {
                    name: storey_name(model, &levels, k, tol),
                    z_bottom: levels[k - 1],
                    z_top: levels[k],
                    height: h,
                    source,
                    source_name: model.source_name(source).to_string(),
                    side,
                    status: if x.is_none() && y.is_none() {
                        CheckStatus::NoResults
                    } else if ratio <= 1.0 {
                        CheckStatus::Pass
                    } else {
                        CheckStatus::Overstressed
                    },
                    x,
                    y,
                    ratio,
                });
            }
        }
    }
    let gov = out
        .storeys
        .iter()
        .enumerate()
        .filter(|(_, s)| s.status != CheckStatus::NoResults)
        .max_by(|a, b| a.1.ratio.total_cmp(&b.1.ratio))
        .map(|(i, _)| i);
    out.governing = gov;
    if let Some(i) = gov {
        let s = &out.storeys[i];
        let (label, d) = match (&s.x, &s.y) {
            (Some(x), Some(y)) => {
                if x.utilisation >= y.utilisation { ("X", x) } else { ("Y", y) }
            }
            (Some(x), None) => ("X", x),
            (None, Some(y)) => ("Y", y),
            (None, None) => unreachable!("storey with results has a direction"),
        };
        let mut t = CheckTrace::new(format!("Storey drift - {} ({} direction), {}", s.name, label, s.source_name));
        let l = TraceUnit::Length;
        let dl = TraceUnit::Dimensionless;
        let sec = t.section("Drift");
        sec.note(format!("column line: joint {} (lower) to joint {} (upper)", d.lower_name, d.upper_name));
        let h = sec.value("", "Storey height", "h", "{zt}-{zb}", &[("zt", s.z_top, l), ("zb", s.z_bottom, l)], s.height, l);
        let de = sec.value(
            "",
            "Elastic inter-storey drift",
            "Δe",
            "{uu}-{ul}",
            &[("uu", d.upper_disp, l), ("ul", d.lower_disp, l)],
            (d.upper_disp - d.lower_disp).abs(),
            l,
        );
        let delta = match params.criterion {
            DriftCriterion::Wind { .. } => sec.value("", "Drift", "Δ", "{De}", &[("De", de, l)], de, l),
            DriftCriterion::Seismic { cd, ie, .. } => {
                sec.value("", "Amplified drift", "Δ", "{Cd}·{De}/{Ie}", &[("Cd", cd, dl), ("De", de, l), ("Ie", ie, dl)], cd * de / ie, l)
            }
        };
        let r = sec.value("", "Drift ratio", "Δ/h", "{D}/{h}", &[("D", delta, l), ("h", h, l)], delta / h, dl);
        sec.check("", "Drift ratio against allowable", "Δ/h", r, Comparison::LessOrEqual, limit_ratio);
        let tor = t.section("Torsional irregularity");
        tor.value(
            "",
            "Maximum over average of extreme drifts",
            "Δmax/Δavg",
            "{max}/(({max}+{min})/2)",
            &[("max", d.max_drift, l), ("min", d.min_drift, l)],
            d.torsion_ratio,
            dl,
        );
        if d.irregularity != TorsionalIrregularity::None {
            tor.note(format!("torsional irregularity type {}", d.irregularity.label()));
        }
        out.trace = Some(t);
    }
    out
}
