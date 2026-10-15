//! Member check driver: evaluates every output station of every requested
//! result source and reports the governing demand/capacity ratio.

use crate::interaction::{Interaction, cb_for_segment, h1_interaction};
use crate::params::{DesignMethod, SteelDesignParams, SteelDesignSettings};
use crate::section::{Classification, SteelSection};
use crate::strength::{
    BendingAxis, CompressionStrength, FlexureStrength, ShearStrength, TensionStrength, compression,
    flexure, shear, tension,
};
use keystone_core::{FrameId, MaterialKind, Model, ResultSource};
use keystone_solver::{AnalysisResults, FrameResult};
use serde::Serialize;

/// Which side of an envelope the demands were taken from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum EnvelopeSide {
    Max,
    Min,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum CheckStatus {
    /// Governing ratio ≤ 1.0.
    Pass,
    /// Governing ratio > 1.0.
    Overstressed,
    /// The shape or a required limit state is outside the implemented scope;
    /// no ratio is reported.
    NotSupported(String),
    /// None of the requested result sources had results for the member.
    NoResults,
}

impl CheckStatus {
    pub fn label(&self) -> &str {
        match self {
            Self::Pass => "OK",
            Self::Overstressed => "Overstressed",
            Self::NotSupported(_) => "Not supported",
            Self::NoResults => "No results",
        }
    }
}

/// Location and demand at which the governing ratio occurred.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GoverningPoint {
    pub source: ResultSource,
    pub side: EnvelopeSide,
    /// Distance from joint i, m.
    pub station: f64,
    /// Equation of the governing ratio ("H1-1a", "H1-1b", or a shear equation).
    pub equation: String,
    /// Demands [P, V2, V3, T, M2, M3] at the station.
    pub forces: [f64; 6],
    pub interaction: Interaction,
    /// Vr2 / Vc2 and Vr3 / Vc3.
    pub shear_2: f64,
    pub shear_3: f64,
}

/// Strengths at the governing point.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemberCapacity {
    pub tension: TensionStrength,
    pub compression: CompressionStrength,
    pub flexure_33: FlexureStrength,
    pub flexure_22: FlexureStrength,
    pub shear_2: ShearStrength,
    pub shear_3: ShearStrength,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MemberCheck {
    pub frame: FrameId,
    pub frame_name: String,
    pub section_name: String,
    pub length: f64,
    pub method: DesignMethod,
    pub status: CheckStatus,
    /// Governing demand/capacity ratio over all stations and sources (0 when not checked).
    pub ratio: f64,
    /// Largest H1 interaction value and largest shear ratios over all stations.
    pub max_interaction: f64,
    pub max_shear_2: f64,
    pub max_shear_3: f64,
    pub governing: Option<GoverningPoint>,
    pub classification: Option<Classification>,
    pub capacity: Option<MemberCapacity>,
    pub notes: Vec<String>,
    /// Calculation record at the governing point (for check sheets and reports).
    pub trace: Option<crate::trace::CheckTrace>,
}

impl MemberCheck {
    fn empty(model: &Model, frame: FrameId, method: DesignMethod) -> Self {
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
            method,
            status: CheckStatus::NoResults,
            ratio: 0.0,
            max_interaction: 0.0,
            max_shear_2: 0.0,
            max_shear_3: 0.0,
            governing: None,
            classification: None,
            capacity: None,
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

/// Lateral-torsional bracing segments `[a, b]` that contain station `x`.
pub(crate) fn segments_at(x: f64, length: f64, lb: f64) -> Vec<(f64, f64)> {
    if !(lb > 0.0) || lb >= length * (1.0 - 1e-9) {
        return vec![(0.0, length)];
    }
    let n = ((length / lb) - 1e-9).ceil().max(1.0) as usize;
    let tol = 1e-9 * length.max(1.0);
    (0..n)
        .map(|k| (k as f64 * lb, ((k + 1) as f64 * lb).min(length)))
        .filter(|&(a, b)| x >= a - tol && x <= b + tol)
        .collect()
}

/// Smallest flexural strength about `axis` over the bracing segments containing `x`.
#[allow(clippy::too_many_arguments)]
fn flexure_at(
    sec: &SteelSection,
    class: &Classification,
    axis: BendingAxis,
    params: &SteelDesignParams,
    segments: &[(f64, f64)],
    stations: &[f64],
    moments: &[f64],
) -> FlexureStrength {
    segments
        .iter()
        .map(|&(a, b)| {
            let cb = params
                .cb
                .unwrap_or_else(|| cb_for_segment(stations, moments, a, b));
            flexure(sec, class, axis, b - a, cb, params.method)
                .expect("flexure scope verified up front")
        })
        .min_by(|p, q| p.available.total_cmp(&q.available))
        .expect("at least one segment")
}

/// Checks one frame for the given result sources. Both sides of each
/// envelope are evaluated at every output station.
pub fn check_frame(
    model: &Model,
    frame_id: FrameId,
    results: &AnalysisResults,
    combos: &[ResultSource],
    params: &SteelDesignParams,
) -> MemberCheck {
    let mut out = MemberCheck::empty(model, frame_id, params.method);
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
    if material.kind != MaterialKind::Steel {
        return out.unsupported(format!("material '{}' is not steel", material.name));
    }
    let sec = match SteelSection::new(&section.shape, material) {
        Ok(s) => s,
        Err(e) => return out.unsupported(e),
    };
    let class = sec.classify();
    out.classification = Some(class.clone());

    let length = out.length;
    let lc33 = params.k33 * params.unbraced_length_ratio_major * length;
    let lc22 = params.k22 * params.unbraced_length_ratio_minor * length;
    let lb = params.unbraced_length_ratio_ltb * length;
    let lcz = params.kz * lb;
    let method = params.method;

    // Member-level strengths that do not depend on the station.
    let comp = match compression(&sec, &class, lc33, lc22, lcz, method) {
        Ok(c) => c,
        Err(e) => return out.unsupported(e),
    };
    for axis in [BendingAxis::Axis33, BendingAxis::Axis22] {
        if let Err(e) = flexure(&sec, &class, axis, lb.min(length), 1.0, method) {
            return out.unsupported(e);
        }
    }
    let tens = tension(&sec, params.net_area_ratio, method);
    let shear_2 = shear(&sec, BendingAxis::Axis33, length, method);
    let shear_3 = shear(&sec, BendingAxis::Axis22, length, method);

    let mut any_compression = false;
    let mut best: Option<(f64, GoverningPoint, FlexureStrength, FlexureStrength)> = None;
    for &source in combos {
        let Some((max, min)) = results.envelope(source) else {
            out.notes.push(format!(
                "{}: no static or envelope results",
                model.source_name(source)
            ));
            continue;
        };
        let sides: Vec<(EnvelopeSide, &FrameResult)> = if std::ptr::eq(max, min) {
            max.frames
                .get(&frame_id)
                .map(|r| vec![(EnvelopeSide::Max, r)])
                .unwrap_or_default()
        } else {
            [(EnvelopeSide::Max, max), (EnvelopeSide::Min, min)]
                .into_iter()
                .filter_map(|(s, r)| r.frames.get(&frame_id).map(|fr| (s, fr)))
                .collect()
        };
        for (side, fr) in sides {
            let m3: Vec<f64> = fr.forces.iter().map(|f| f[5]).collect();
            let m2: Vec<f64> = fr.forces.iter().map(|f| f[4]).collect();
            for (&x, forces) in fr.stations.iter().zip(&fr.forces) {
                let segs = segments_at(x, length, lb);
                let f33 = flexure_at(
                    &sec,
                    &class,
                    BendingAxis::Axis33,
                    params,
                    &segs,
                    &fr.stations,
                    &m3,
                );
                let f22 = flexure_at(
                    &sec,
                    &class,
                    BendingAxis::Axis22,
                    params,
                    &segs,
                    &fr.stations,
                    &m2,
                );
                let p = forces[0];
                let pc = if p < 0.0 {
                    any_compression = true;
                    comp.available
                } else {
                    tens.available
                };
                let inter =
                    h1_interaction(p, pc, forces[5], f33.available, forces[4], f22.available);
                let v2 = forces[1].abs() / shear_2.available;
                let v3 = forces[2].abs() / shear_3.available;
                out.max_interaction = out.max_interaction.max(inter.ratio);
                out.max_shear_2 = out.max_shear_2.max(v2);
                out.max_shear_3 = out.max_shear_3.max(v3);
                let (ratio, equation) = if inter.ratio >= v2 && inter.ratio >= v3 {
                    (inter.ratio, inter.equation.to_string())
                } else if v2 >= v3 {
                    (v2, shear_2.equation.to_string())
                } else {
                    (v3, shear_3.equation.to_string())
                };
                if best.as_ref().is_none_or(|b| ratio > b.0) {
                    let point = GoverningPoint {
                        source,
                        side,
                        station: x,
                        equation,
                        forces: *forces,
                        interaction: inter,
                        shear_2: v2,
                        shear_3: v3,
                    };
                    best = Some((ratio, point, f33, f22));
                }
            }
        }
    }
    let Some((ratio, point, f33, f22)) = best else {
        out.status = CheckStatus::NoResults;
        return out;
    };
    out.ratio = ratio;
    out.status = if out.ratio <= 1.0 {
        CheckStatus::Pass
    } else {
        CheckStatus::Overstressed
    };
    if any_compression {
        let kl_r = comp.slenderness_33.max(comp.slenderness_22);
        if kl_r > 200.0 {
            out.notes.push(format!(
                "compression slenderness Lc/r = {kl_r:.0} exceeds the recommended 200 (E2)"
            ));
        }
    }
    out.governing = Some(point);
    out.capacity = Some(MemberCapacity {
        tension: tens,
        compression: comp,
        flexure_33: f33,
        flexure_22: f22,
        shear_2,
        shear_3,
    });
    out
}

/// Checks every frame whose section material is steel. Shapes outside the
/// implemented scope (angles, tees, general sections) are returned with a
/// `NotSupported` status rather than skipped silently.
pub fn check_model(
    model: &Model,
    results: &AnalysisResults,
    combos: &[ResultSource],
    settings: &SteelDesignSettings,
) -> Vec<MemberCheck> {
    model
        .frames
        .iter()
        .filter(|(_, f)| {
            model
                .sections
                .get(f.section)
                .and_then(|s| model.materials.get(s.material))
                .is_some_and(|m| m.kind == MaterialKind::Steel)
        })
        .map(|(id, _)| check_frame(model, id, results, combos, settings.params_for(id)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bracing_segments() {
        assert_eq!(segments_at(3.0, 8.0, 8.0), vec![(0.0, 8.0)]);
        assert_eq!(segments_at(1.0, 8.0, 4.0), vec![(0.0, 4.0)]);
        assert_eq!(segments_at(4.0, 8.0, 4.0), vec![(0.0, 4.0), (4.0, 8.0)]);
        // 0.4 of 10 m: segments [0,4], [4,8], [8,10].
        assert_eq!(segments_at(9.0, 10.0, 4.0), vec![(8.0, 10.0)]);
        assert_eq!(segments_at(10.0, 10.0, 4.0), vec![(8.0, 10.0)]);
    }
}
