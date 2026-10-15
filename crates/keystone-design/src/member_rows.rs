//! Flat per-member design rows: one row per designed frame for tables, the
//! command line, labels and colours, built from the steel or concrete results.

use crate::concrete::{ConcreteDesign, ConcreteMemberKind};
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
    /// Governing demand/capacity ratio (steel members and concrete columns).
    pub ratio: Option<f64>,
    /// Ratio the colour is taken from: `ratio`, or for concrete beams the
    /// larger required over maximum longitudinal steel (As,req / As,max).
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
    /// Concrete columns: longitudinal steel ratio.
    pub rho: Option<f64>,
    pub notes: Vec<String>,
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
            rho: None,
            notes: notes.to_vec(),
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
        DesignCode::Aisc360_16 => format!("AISC 360-16 {}", s.steel.defaults.method.label()),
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

pub fn concrete_rows(designs: &[ConcreteDesign], settings: &DesignSettings) -> Vec<MemberRow> {
    designs
        .iter()
        .map(|d| {
            let kind = match d.kind {
                Some(ConcreteMemberKind::Beam) => RowKind::ConcreteBeam,
                Some(ConcreteMemberKind::Column) => RowKind::ConcreteColumn,
                None => RowKind::Concrete,
            };
            let mut r = MemberRow::base(kind, d.frame, &d.frame_name, &d.section_name, &d.status, &d.notes);
            let checked = matches!(d.status, CheckStatus::Pass | CheckStatus::Overstressed);
            if let Some(g) = &d.governing {
                r.source = Some(g.source);
                r.station = Some(g.station);
                r.governing = g.item.clone();
            }
            if let Some(b) = d.beam.as_ref().filter(|_| checked) {
                r.as_top = Some(b.max_as_top);
                r.as_bottom = Some(b.max_as_bottom);
                r.av_s = Some(b.max_av_s);
                r.color_ratio = beam_steel_ratio(d, settings.concrete_params(d.frame).beam_rho_max);
            }
            if let Some(c) = d.column.as_ref().filter(|_| checked) {
                r.rho = Some(c.rho);
                r.ratio = d.ratio;
                r.color_ratio = d.ratio;
            }
            r
        })
        .collect()
}

