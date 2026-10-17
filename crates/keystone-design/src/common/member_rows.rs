//! Flat per-member design rows: one row per designed frame for tables, the
//! command line, labels and colours, built from the steel or concrete results.

use crate::concrete::aci318::{ConcreteDesign, ConcreteGoverning, ConcreteMemberKind};
use crate::common::dispatch::ConcreteResults;
use crate::{CheckStatus, DesignCode, DesignSettings, SteelCheckResults};
use keystone_core::{FrameId, ResultSource};


/// What a design row describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Steel,
    ConcreteBeam,
    ConcreteColumn,
    /// Concrete member whose type could not be resolved (not supported).
    Concrete,
}

impl RowKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Steel => "Steel",
            Self::ConcreteBeam => "Concrete beam",
            Self::ConcreteColumn => "Concrete column",
            Self::Concrete => "Concrete",
        }
    }
}

/// One designed member, flattened for tables, labels and colours.
#[derive(Debug, Clone, PartialEq)]
pub struct MemberRow {
    pub kind: RowKind,
    pub frame: FrameId,
    pub frame_name: String,
    pub section_name: String,
    pub status: CheckStatus,
    /// Governing demand/capacity ratio (steel members, concrete columns and
    /// concrete beams in check mode).
    pub ratio: Option<f64>,
    /// Ratio the colour is taken from: `ratio`, or for concrete beams in
    /// design mode the larger required over maximum longitudinal steel
    /// (As,req / As,max).
    pub color_ratio: Option<f64>,
    pub source: Option<ResultSource>,
    /// Governing station, m from joint i.
    pub station: Option<f64>,
    /// Governing equation, clause or item.
    pub governing: String,
    /// Concrete beams: largest required top and bottom steel (m²) and shear steel Av/s (m²/m).
    pub as_top: Option<f64>,
    pub as_bottom: Option<f64>,
    pub av_s: Option<f64>,
    /// Concrete beams in check mode: provided top, bottom steel (m²) and stirrups Av/s (m²/m).
    pub provided: Option<[f64; 3]>,
    /// Concrete columns: longitudinal steel ratio.
    pub rho: Option<f64>,
    pub notes: Vec<String>,
    /// Live load reduction factor of the member's design forces (the
    /// smallest of its cases), when live load reduction is on.
    pub live_reduction: Option<f64>,
}

impl MemberRow {
    pub fn base(kind: RowKind, frame: FrameId, frame_name: &str, section_name: &str, status: &CheckStatus, notes: &[String]) -> Self {
        Self {
            kind,
            frame,
            frame_name: frame_name.to_string(),
            section_name: section_name.to_string(),
            status: status.clone(),
            ratio: None,
            color_ratio: None,
            source: None,
            station: None,
            governing: String::new(),
            as_top: None,
            as_bottom: None,
            av_s: None,
            provided: None,
            rho: None,
            notes: notes.to_vec(),
            live_reduction: None,
        }
    }

    /// True when the member has a ratio or required steel (passed or overstressed).
    pub fn is_checked(&self) -> bool {
        matches!(self.status, CheckStatus::Pass | CheckStatus::Overstressed)
    }

    /// Reason for a status without a ratio.
    pub fn reason(&self) -> Option<&str> {
        match &self.status {
            CheckStatus::NotSupported(r) => Some(r),
            CheckStatus::NoResults => Some("no results for the design combinations"),
            _ => None,
        }
    }
}


/// Code label of the steel settings.
pub fn steel_code_label(s: &DesignSettings) -> String {
    match s.steel.code {
        // The selected AISC 360 edition ("AISC 360-16 LRFD", "AISC 360-22 ASD").
        DesignCode::Aisc360_16 => format!("{} {}", s.steel_standard().edition, s.steel.defaults.method.label()),
        DesignCode::En1993_1_1 => "EN 1993-1-1".into(),
    }
}

pub fn steel_rows(checks: &SteelCheckResults) -> Vec<MemberRow> {
    match checks {
        SteelCheckResults::Aisc360_16(v) => v
            .iter()
            .map(|c| {
                let mut r = MemberRow::base(RowKind::Steel, c.frame, &c.frame_name, &c.section_name, &c.status, &c.notes);
                if c.governing.is_some() && matches!(c.status, CheckStatus::Pass | CheckStatus::Overstressed) {
                    r.ratio = Some(c.ratio);
                    r.color_ratio = Some(c.ratio);
                }
                if let Some(g) = &c.governing {
                    r.source = Some(g.source);
                    r.station = Some(g.station);
                    r.governing = g.equation.clone();
                }
                r
            })
            .collect(),
        SteelCheckResults::En1993_1_1(v) => v
            .iter()
            .map(|c| {
                let mut r = MemberRow::base(RowKind::Steel, c.frame, &c.frame_name, &c.section_name, &c.status, &c.notes);
                if c.governing.is_some() && matches!(c.status, CheckStatus::Pass | CheckStatus::Overstressed) {
                    r.ratio = Some(c.ratio);
                    r.color_ratio = Some(c.ratio);
                }
                if let Some(g) = &c.governing {
                    r.source = Some(g.source);
                    r.station = Some(g.station);
                    r.governing = g.check.clone();
                }
                r
            })
            .collect(),
    }
}

/// As,req / As,max of a concrete beam (the tension steel limit of the parameters).
pub fn beam_steel_ratio(d: &ConcreteDesign, rho_max: f64) -> Option<f64> {
    let b = d.beam.as_ref()?;
    let cap = |dd: f64| rho_max * b.width * dd;
    let top = if cap(b.d_top) > 0.0 { b.max_as_top / cap(b.d_top) } else { 0.0 };
    let bottom = if cap(b.d_bottom) > 0.0 { b.max_as_bottom / cap(b.d_bottom) } else { 0.0 };
    let r = top.max(bottom);
    Some(if d.status == CheckStatus::Overstressed { r.max(1.0 + 1e-6) } else { r })
}

/// Beam values of a concrete row.
struct BeamSummary {
    as_top: f64,
    as_bottom: f64,
    av_s: f64,
    /// Larger As,req / As,max (design-mode colour).
    steel_use: f64,
    /// Check mode: provided steel and the utilisation.
    provided: Option<[f64; 3]>,
    ratio: Option<f64>,
}

/// Code-independent parts of a concrete design.
struct ConcreteSummary<'a> {
    frame: FrameId,
    frame_name: &'a str,
    section_name: &'a str,
    status: &'a CheckStatus,
    notes: &'a [String],
    kind: Option<ConcreteMemberKind>,
    governing: Option<&'a ConcreteGoverning>,
    ratio: Option<f64>,
    beam: Option<BeamSummary>,
    column_rho: Option<f64>,
}

fn concrete_row(s: ConcreteSummary) -> MemberRow {
    let kind = match s.kind {
        Some(ConcreteMemberKind::Beam) => RowKind::ConcreteBeam,
        Some(ConcreteMemberKind::Column) => RowKind::ConcreteColumn,
        None => RowKind::Concrete,
    };
    let mut r = MemberRow::base(kind, s.frame, s.frame_name, s.section_name, s.status, s.notes);
    let checked = matches!(s.status, CheckStatus::Pass | CheckStatus::Overstressed);
    if let Some(g) = s.governing {
        r.source = Some(g.source);
        r.station = Some(g.station);
        r.governing = g.item.clone();
    }
    if let Some(b) = s.beam.filter(|_| checked) {
        r.as_top = Some(b.as_top);
        r.as_bottom = Some(b.as_bottom);
        r.av_s = Some(b.av_s);
        r.provided = b.provided;
        if let Some(ratio) = b.ratio {
            // Check mode: coloured by the utilisation of the provided bars.
            r.ratio = Some(ratio);
            r.color_ratio = Some(ratio);
        } else {
            let use_ = if *s.status == CheckStatus::Overstressed { b.steel_use.max(1.0 + 1e-6) } else { b.steel_use };
            r.color_ratio = Some(use_);
        }
    }
    if let Some(rho) = s.column_rho.filter(|_| checked) {
        r.rho = Some(rho);
        r.ratio = s.ratio;
        r.color_ratio = s.ratio;
    }
    r
}

/// Rows of a concrete design run (ACI 318-19 or EN 1992-1-1).
pub fn concrete_rows(results: &ConcreteResults, settings: &DesignSettings) -> Vec<MemberRow> {
    match results {
        ConcreteResults::Aci318_19(v) => v
            .iter()
            .map(|d| {
                let rho_max = settings.concrete_params(d.frame).beam_rho_max;
                let beam = d.beam.as_ref().map(|b| {
                    let use_of = |a: f64, dd: f64| {
                        let cap = rho_max * b.width * dd;
                        if cap > 0.0 { a / cap } else { 0.0 }
                    };
                    BeamSummary {
                        as_top: b.max_as_top,
                        as_bottom: b.max_as_bottom,
                        av_s: b.max_av_s,
                        steel_use: use_of(b.max_as_top, b.d_top).max(use_of(b.max_as_bottom, b.d_bottom)),
                        provided: b.provided,
                        ratio: b.ratio,
                    }
                });
                concrete_row(ConcreteSummary {
                    frame: d.frame,
                    frame_name: &d.frame_name,
                    section_name: &d.section_name,
                    status: &d.status,
                    notes: &d.notes,
                    kind: d.kind,
                    governing: d.governing.as_ref(),
                    ratio: d.ratio,
                    beam,
                    column_rho: d.column.as_ref().map(|c| c.rho),
                })
            })
            .collect(),
        ConcreteResults::En1992_1_1(v) => v
            .iter()
            .map(|d| {
                let beam = d.beam.as_ref().map(|b| BeamSummary {
                    as_top: b.max_as_top,
                    as_bottom: b.max_as_bottom,
                    av_s: b.max_asw_s,
                    steel_use: if b.as_max > 0.0 { b.max_as_top.max(b.max_as_bottom) / b.as_max } else { 0.0 },
                    provided: b.provided,
                    ratio: b.ratio,
                });
                concrete_row(ConcreteSummary {
                    frame: d.frame,
                    frame_name: &d.frame_name,
                    section_name: &d.section_name,
                    status: &d.status,
                    notes: &d.notes,
                    kind: d.kind,
                    governing: d.governing.as_ref(),
                    ratio: d.ratio,
                    beam,
                    column_rho: d.column.as_ref().map(|c| c.rho),
                })
            })
            .collect(),
    }
}

