//! Steel and concrete design of member sets ([`keystone_core::MemberSet`]).
//!
//! A frame that belongs to a valid member set is designed as part of the
//! whole set: the set is checked as one member running from its first to its
//! last joint, with
//!
//! * unbraced lengths (Lc, Lb, Lcr) taken as fractions of the set length, so
//!   the default ratio of 1.0 means "unbraced over the whole set"; brace points
//!   at the inner joints are modelled with an overwrite of the unbraced length
//!   ratios (e.g. Lb/L = 1/3 for a set of three equal frames);
//! * Cb (AISC 360-16 F1-1) and C1 / Cm (EN 1993-1-1) from the moment diagram
//!   of the whole set;
//! * demands from every output station of every frame, as one diagram along
//!   the set, for both sides of each envelope;
//! * the design parameters (overwrites) of the first frame of the set that has
//!   an overwrite, or the defaults.
//!
//! Concrete sets (ACI 318-19, EN 1992-1-1) work the same way: a column set
//! has the unbraced lengths of the whole set (k·ℓu, l0 as fractions of it) and
//! its end moments for the moment ratios; a beam set has the span moments of
//! the whole continuous beam, so the points of zero moment of EN 1992-1-1
//! 5.3.2.1 (effective flange width) are found across the supports, and the
//! clear span of ACI 318-19 6.3.2.1 is the set length less its end offsets.
//! The required steel is reported at every station of the set, for each of
//! its frames (as one member, like the steel sets).
//!
//! Every frame of the set is reported with the same ratio, governing point and
//! calculation record; stations are measured from the start of the set.
//!
//! The set is checked by building the member it describes: a frame from the
//! set's first to its last joint, with the section of its frames, whose
//! results are the frame results of the pieces placed end to end (forces of
//! frames drawn against the set direction are turned into the set's local
//! axes). The code engines then run unchanged on that member.
//!
//! A set is designed frame by frame (with a note) when its frames are not one
//! continuous straight member, have different sections, or are rotated
//! differently about their axes.

use crate::common::dispatch::Traces;
use crate::common::status::EnvelopeSide;
use crate::steel::aisc360::check::MemberCheck;
use crate::steel::aisc360::edition::Spec;
use crate::steel::en1993::Ec3MemberCheck;
use crate::steel::en1993::params::{Ec3DesignSettings, Ec3Params};
use crate::common::settings::SteelDesignSettings;
use crate::steel::aisc360::params::SteelDesignParams;
use crate::common::trace::CheckTrace;
use crate::concrete::aci318::check::ConcreteDesign;
use crate::concrete::aci318::params::{ConcreteDesignParams, ConcreteDesignSettings};
use crate::concrete::en1992::{Ec2Design, Ec2Ndp};
use keystone_core::{
    CaseId, ComboId, FrameId, MaterialKind, MemberSetId, Model, ResultSource, SetLayout,
};
use keystone_solver::{
    AnalysisResults, AnalysisStats, CaseResult, ComboResult, FrameResult, SpectrumResult,
    StaticResult,
};
use rayon::prelude::*;
use std::collections::BTreeMap;

/// A member set prepared for design: the set as one frame of a copy of the
/// model, and how the results of its frames map onto it.
#[derive(Debug, Clone)]
pub struct SetMember {
    pub set: MemberSetId,
    pub name: String,
    /// The frames of the set, in order.
    pub frames: Vec<FrameId>,
    pub layout: SetLayout,
    /// The model with the set added as one frame.
    model: Model,
    /// That frame.
    frame: FrameId,
    /// Per piece: sign of P/T, V2/M2 and V3/M3 in the set's local axes.
    signs: Vec<[f64; 3]>,
}

impl SetMember {
    /// Prepares set `set` of `model`, or says why it is designed frame by frame.
    pub fn new(model: &Model, set: MemberSetId) -> Result<Self, String> {
        let s = model
            .member_sets
            .get(set)
            .ok_or("the member set does not exist")?;
        let layout = keystone_core::groups::member_set::layout(model, &s.frames)?;
        let first = &model.frames[s.frames[0]];
        if s.frames
            .iter()
            .any(|&f| model.frames[f].section != first.section)
        {
            return Err("its frames have different sections".into());
        }
        let p0 = layout.pieces[0];
        let last = *layout.pieces.last().expect("two or more pieces");
        let lf = &model.frames[last.frame];
        // The set's frame keeps the first frame's local 2 axis: the rotation
        // about an axis of the opposite sense has the opposite sign.
        let angle = if p0.reversed {
            -first.angle
        } else {
            first.angle
        };
        let end_i = |reversed: bool, f: &keystone_core::Frame| {
            if reversed {
                ((f.releases.j, f.releases.spring_j), f.offsets.j)
            } else {
                ((f.releases.i, f.releases.spring_i), f.offsets.i)
            }
        };
        let (rel_i, off_i) = end_i(p0.reversed, first);
        let (rel_j, off_j) = end_i(!last.reversed, lf);
        let mut virt = model.clone();
        let frame = virt.frames.insert(keystone_core::Frame {
            name: s.name.clone(),
            joint_i: layout.start_joint,
            joint_j: layout.end_joint,
            section: first.section,
            angle,
            releases: keystone_core::Releases { i: rel_i.0, j: rel_j.0, spring_i: rel_i.1, spring_j: rel_j.1 },
            offsets: keystone_core::EndOffsets {
                i: off_i,
                j: off_j,
                rigid_factor: first.offsets.rigid_factor,
            },
            auto_select: first.auto_select,
            insertion: first.insertion,
            modifiers: first.modifiers,
            axes_reference: first.axes_reference,
            line_spring: first.line_spring,
            release_type: None,
            modifier_set: None,
            curve: None,
        });
        let axes = |m: &Model, f: FrameId| {
            let (a, b) = m.frame_endpoints(f);
            keystone_solver::elements::frame::local_axes(a, b, m.frames[f].local_angle(a, b))
        };
        let set_axes = axes(&virt, frame).ok_or("the set has zero length")?;
        let mut signs = Vec::with_capacity(layout.pieces.len());
        for p in &layout.pieces {
            let r = axes(model, p.frame).ok_or("a frame of the set has zero length")?;
            // Cosines between the set's local axes and the frame's.
            let c = |k: usize| (0..3).map(|n| set_axes[(k, n)] * r[(k, n)]).sum::<f64>();
            let face = c(0).signum();
            let (c2, c3) = (c(1), c(2));
            if c2.abs() < 0.999 || c3.abs() < 0.999 {
                return Err(format!(
                    "frame {} is rotated differently about its axis",
                    model.frames[p.frame].name
                ));
            }
            signs.push([1.0, face * c2.signum(), face * c3.signum()]);
        }
        Ok(Self {
            set,
            name: s.name.clone(),
            frames: s.frames.clone(),
            layout,
            model: virt,
            frame,
            signs,
        })
    }

    /// The frames of the set are designed together only when they are of
    /// the material of the design (steel or concrete).
    fn is_kind(&self, kind: MaterialKind) -> bool {
        let m = &self.model;
        m.sections
            .get(m.frames[self.frame].section)
            .and_then(|s| m.materials.get(s.material))
            .is_some_and(|x| x.kind == kind)
    }

    /// ACI 318-19 design of the whole set (concrete).
    pub fn design_aci(&self, results: &AnalysisResults, sources: &[ResultSource], params: &ConcreteDesignParams) -> ConcreteDesign {
        self.design_aci_with(results, sources, params, Traces::Keep)
    }

    fn design_aci_with(&self, results: &AnalysisResults, sources: &[ResultSource], params: &ConcreteDesignParams, traces: Traces) -> ConcreteDesign {
        let r = self.results(results, sources);
        crate::concrete::aci318::check::design_frame_with(&self.model, self.frame, &r, sources, params, traces, None)
    }

    /// EN 1992-1-1 design of the whole set (concrete).
    pub fn design_ec2(&self, results: &AnalysisResults, sources: &[ResultSource], params: &ConcreteDesignParams, ndp: &Ec2Ndp) -> Ec2Design {
        self.design_ec2_with(results, sources, params, ndp, Traces::Keep)
    }

    fn design_ec2_with(&self, results: &AnalysisResults, sources: &[ResultSource], params: &ConcreteDesignParams, ndp: &Ec2Ndp, traces: Traces) -> Ec2Design {
        let r = self.results(results, sources);
        crate::concrete::en1992::check::design_frame_with(&self.model, self.frame, &r, sources, params, ndp, traces)
    }

    /// The results of one side of a source along the set (stations from the
    /// set start), and whether the source is an envelope.
    pub fn frame_result(
        &self,
        results: &AnalysisResults,
        source: ResultSource,
        side: EnvelopeSide,
    ) -> Option<(FrameResult, bool)> {
        let (max, min) = results.envelope(source)?;
        let envelope = !std::ptr::eq(max, min);
        let (this, other) = match side {
            EnvelopeSide::Max => (max, min),
            EnvelopeSide::Min => (min, max),
        };
        let mut out = FrameResult {
            stations: Vec::new(),
            forces: Vec::new(),
            deflections: Vec::new(),
        };
        for (p, signs) in self.layout.pieces.iter().zip(&self.signs) {
            let a = this.frames.get(&p.frame)?;
            let b = other.frames.get(&p.frame)?;
            let n = a.stations.len().min(a.forces.len()).min(b.forces.len());
            let order: Vec<usize> = if p.reversed {
                (0..n).rev().collect()
            } else {
                (0..n).collect()
            };
            for i in order {
                let x = a.stations[i];
                out.stations
                    .push(p.start + if p.reversed { p.length - x } else { x });
                // A component that changes sign takes the other side of the
                // envelope: max(-v) = -min(v).
                let mut f = [0.0; 6];
                for (k, v) in f.iter_mut().enumerate() {
                    let s = signs[k % 3];
                    *v = if s > 0.0 {
                        a.forces[i][k]
                    } else {
                        -b.forces[i][k]
                    };
                }
                out.forces.push(f);
                out.deflections
                    .push(a.deflections.get(i).copied().unwrap_or([0.0; 3]));
            }
        }
        Some((out, envelope))
    }

    /// Results of the set's frame alone, for `sources`.
    fn results(&self, results: &AnalysisResults, sources: &[ResultSource]) -> AnalysisResults {
        let mut cases: BTreeMap<CaseId, CaseResult> = BTreeMap::new();
        let mut combos: BTreeMap<ComboId, ComboResult> = BTreeMap::new();
        let side = |fr: Option<FrameResult>| {
            let mut frames = BTreeMap::new();
            if let Some(fr) = fr {
                frames.insert(self.frame, fr);
            }
            StaticResult {
                displacements: BTreeMap::new(),
                reactions: BTreeMap::new(),
                frames,
                areas: BTreeMap::new(),
                generated_reactions: BTreeMap::new(),
                constraint_forces: BTreeMap::new(),
                frame_nodes: Vec::new(),
                diaphragm_forces: BTreeMap::new(),
                generated_constraint_forces: BTreeMap::new(),
                line_springs: BTreeMap::new(),
                area_springs: BTreeMap::new(),
                base_reaction: [0.0; 6],
            }
        };
        for &src in sources {
            let Some((max, min)) = results.envelope(src) else {
                continue;
            };
            let envelope = !std::ptr::eq(max, min);
            let mx = side(
                self.frame_result(results, src, EnvelopeSide::Max)
                    .map(|r| r.0),
            );
            match src {
                ResultSource::Case(id) if !envelope => {
                    cases.insert(id, CaseResult::Static(mx));
                }
                ResultSource::Case(id) => {
                    let mn = side(
                        self.frame_result(results, src, EnvelopeSide::Min)
                            .map(|r| r.0),
                    );
                    cases.insert(
                        id,
                        CaseResult::Spectrum(SpectrumResult {
                            max: mx,
                            min: mn,
                            modes: Vec::new(),
                            rules: None,
                        }),
                    );
                }
                ResultSource::Combo(id) => {
                    let mn = side(
                        self.frame_result(results, src, EnvelopeSide::Min)
                            .map(|r| r.0),
                    );
                    combos.insert(id, ComboResult { max: mx, min: mn });
                }
            }
        }
        AnalysisResults {
            cases,
            combos,
            warnings: Vec::new(),
            stats: AnalysisStats::default(),
            mesh: Default::default(),
        }
    }

    /// The design parameters of the set: those of its first frame with an
    /// overwrite, or the defaults.
    pub fn params<'a, P>(&self, overrides: &'a BTreeMap<FrameId, P>, defaults: &'a P) -> &'a P {
        self.frames
            .iter()
            .find_map(|f| overrides.get(f))
            .unwrap_or(defaults)
    }

    /// The frame of the set with an overwrite that the set uses, if any.
    pub fn overwrite_frame<P>(&self, overrides: &BTreeMap<FrameId, P>) -> Option<FrameId> {
        self.frames
            .iter()
            .copied()
            .find(|f| overrides.contains_key(f))
    }

    /// A one-line description of the set for notes.
    pub fn describe(&self, model: &Model) -> String {
        let names: Vec<&str> = self
            .frames
            .iter()
            .map(|&f| model.frames.name_of(f))
            .collect();
        format!(
            "designed as member set {} (frames {}, L = {:.3} m); stations are measured from joint {}",
            self.name,
            names.join(", "),
            self.layout.length,
            model.joints.name_of(self.layout.start_joint)
        )
    }

    /// AISC 360-16 check of the whole set.
    pub fn check_aisc(
        &self,
        results: &AnalysisResults,
        sources: &[ResultSource],
        params: &SteelDesignParams,
    ) -> MemberCheck {
        self.check_aisc_with(results, sources, params, Traces::Keep, Spec::V16)
    }

    fn check_aisc_with(
        &self,
        results: &AnalysisResults,
        sources: &[ResultSource],
        params: &SteelDesignParams,
        traces: Traces,
        spec: Spec,
    ) -> MemberCheck {
        let r = self.results(results, sources);
        crate::steel::aisc360::check::check_frame_with(&self.model, self.frame, &r, sources, params, traces, spec)
    }

    /// EN 1993-1-1 check of the whole set.
    pub fn check_ec3(
        &self,
        results: &AnalysisResults,
        sources: &[ResultSource],
        params: &Ec3Params,
    ) -> Ec3MemberCheck {
        self.check_ec3_with(results, sources, params, Traces::Keep)
    }

    fn check_ec3_with(
        &self,
        results: &AnalysisResults,
        sources: &[ResultSource],
        params: &Ec3Params,
        traces: Traces,
    ) -> Ec3MemberCheck {
        let r = self.results(results, sources);
        crate::steel::en1993::check::check_frame_with(&self.model, self.frame, &r, sources, params, traces)
    }

    /// AISC 360-16 record at station `index` of the set's diagram.
    pub fn trace_aisc_at(
        &self,
        model: &Model,
        results: &AnalysisResults,
        source: ResultSource,
        side: EnvelopeSide,
        index: usize,
        params: &SteelDesignParams,
    ) -> Option<CheckTrace> {
        self.trace_aisc_at_in(model, results, source, side, index, params, Spec::V16)
    }

    /// [`Self::trace_aisc_at`] to the AISC 360 edition `spec`.
    #[allow(clippy::too_many_arguments)]
    fn trace_aisc_at_in(
        &self,
        model: &Model,
        results: &AnalysisResults,
        source: ResultSource,
        side: EnvelopeSide,
        index: usize,
        params: &SteelDesignParams,
        spec: Spec,
    ) -> Option<CheckTrace> {
        let r = self.results(results, &[source]);
        let t = crate::steel::aisc360::check::trace_frame_at_in(&self.model, self.frame, &r, source, side, index, params, spec)?;
        Some(self.relabel(model, t))
    }

    /// EN 1993-1-1 record at station `index` of the set's diagram.
    pub fn trace_ec3_at(
        &self,
        model: &Model,
        results: &AnalysisResults,
        source: ResultSource,
        side: EnvelopeSide,
        index: usize,
        params: &Ec3Params,
    ) -> Option<CheckTrace> {
        let r = self.results(results, &[source]);
        let t = crate::steel::en1993::check::trace_frame_at(
            &self.model,
            self.frame,
            &r,
            source,
            side,
            index,
            params,
        )?;
        Some(self.relabel(model, t))
    }

    /// ACI 318-19 concrete record at station `index` of the set's diagram.
    pub fn trace_aci_concrete_at(
        &self,
        model: &Model,
        results: &AnalysisResults,
        source: ResultSource,
        side: EnvelopeSide,
        index: usize,
        params: &ConcreteDesignParams,
    ) -> Option<CheckTrace> {
        let r = self.results(results, &[source]);
        let t = crate::concrete::aci318::trace::trace_frame_at(&self.model, self.frame, &r, source, side, index, params)?;
        Some(self.relabel(model, t))
    }

    /// EN 1992-1-1 concrete record at station `index` of the set's diagram.
    #[allow(clippy::too_many_arguments)]
    pub fn trace_ec2_concrete_at(
        &self,
        model: &Model,
        results: &AnalysisResults,
        source: ResultSource,
        side: EnvelopeSide,
        index: usize,
        params: &ConcreteDesignParams,
        ndp: &Ec2Ndp,
    ) -> Option<CheckTrace> {
        let r = self.results(results, &[source]);
        let t = crate::concrete::en1992::trace::trace_frame_at(&self.model, self.frame, &r, source, side, index, params, ndp)?;
        Some(self.relabel(model, t))
    }

    /// Names the set in a record and adds a section describing it.
    fn relabel(&self, model: &Model, mut t: CheckTrace) -> CheckTrace {
        t.title = t.title.replacen(
            &format!(" frame {} (", self.name),
            &format!(" member set {} (", self.name),
            1,
        );
        let mut s = crate::common::trace::TraceSection {
            heading: "Member set".into(),
            steps: Vec::new(),
        };
        let names: Vec<&str> = self
            .frames
            .iter()
            .map(|&f| model.frames.name_of(f))
            .collect();
        s.note(format!(
            "Frames {} are designed together as member set {}: one member of length {:.3} m from \
             joint {} to joint {}. Unbraced lengths are fractions of the set length, moment \
             diagrams and demands run over the whole set, and x is measured from joint {}.",
            names.join(", "),
            self.name,
            self.layout.length,
            model.joints.name_of(self.layout.start_joint),
            model.joints.name_of(self.layout.end_joint),
            model.joints.name_of(self.layout.start_joint),
        ));
        t.sections.insert(0, s);
        t
    }

    /// The set's check as reported for one of its frames.
    fn for_frame<C: SetCheck>(&self, model: &Model, check: &C, frame: FrameId) -> C {
        let mut c = check.clone();
        c.assign(frame, model.frames.name_of(frame).to_string());
        c.notes_mut().insert(0, self.describe(model));
        if let Some(t) = c.trace_mut() {
            *t = self.relabel(model, std::mem::take(t));
        }
        c
    }
}

/// What the set machinery needs from a code's member check.
trait SetCheck: Clone + Send + Sync {
    fn assign(&mut self, frame: FrameId, name: String);
    fn notes_mut(&mut self) -> &mut Vec<String>;
    fn trace_mut(&mut self) -> Option<&mut CheckTrace>;
}

impl SetCheck for MemberCheck {
    fn assign(&mut self, frame: FrameId, name: String) {
        self.frame = frame;
        self.frame_name = name;
    }
    fn notes_mut(&mut self) -> &mut Vec<String> {
        &mut self.notes
    }
    fn trace_mut(&mut self) -> Option<&mut CheckTrace> {
        self.trace.as_mut()
    }
}

impl SetCheck for ConcreteDesign {
    fn assign(&mut self, frame: FrameId, name: String) {
        self.frame = frame;
        self.frame_name = name;
    }
    fn notes_mut(&mut self) -> &mut Vec<String> {
        &mut self.notes
    }
    fn trace_mut(&mut self) -> Option<&mut CheckTrace> {
        self.trace.as_mut()
    }
}

impl SetCheck for Ec2Design {
    fn assign(&mut self, frame: FrameId, name: String) {
        self.frame = frame;
        self.frame_name = name;
    }
    fn notes_mut(&mut self) -> &mut Vec<String> {
        &mut self.notes
    }
    fn trace_mut(&mut self) -> Option<&mut CheckTrace> {
        self.trace.as_mut()
    }
}

impl SetCheck for Ec3MemberCheck {
    fn assign(&mut self, frame: FrameId, name: String) {
        self.frame = frame;
        self.frame_name = name;
    }
    fn notes_mut(&mut self) -> &mut Vec<String> {
        &mut self.notes
    }
    fn trace_mut(&mut self) -> Option<&mut CheckTrace> {
        self.trace.as_mut()
    }
}

/// The prepared set of a frame: `None` when the frame is in no set,
/// `Some(Err)` when its set is designed frame by frame.
pub fn set_member_of(model: &Model, frame: FrameId) -> Option<Result<SetMember, String>> {
    set_member_of_kind(model, frame, MaterialKind::Steel)
}

/// [`set_member_of`] for the frames of material `kind` (steel or concrete design).
pub fn set_member_of_kind(model: &Model, frame: FrameId, kind: MaterialKind) -> Option<Result<SetMember, String>> {
    let set = model.member_set_of(frame)?;
    Some(SetMember::new(model, set).and_then(|s| {
        if s.is_kind(kind) {
            Ok(s)
        } else if kind == MaterialKind::Steel {
            Err("it is not a steel member".into())
        } else {
            Err("it is not a concrete member".into())
        }
    }))
}

fn fallback_note(model: &Model, frame: FrameId, reason: &str) -> String {
    let name = model
        .member_set_of(frame)
        .map_or("?", |s| model.member_sets.name_of(s));
    format!("member set {name} is designed frame by frame: {reason}")
}

fn is_steel(model: &Model, f: &keystone_core::Frame) -> bool {
    model
        .sections
        .get(f.section)
        .and_then(|s| model.materials.get(s.material))
        .is_some_and(|m| m.kind == MaterialKind::Steel)
}

/// Checks `frames` with sets designed once and shared by their frames.
///
/// The sets are prepared and checked first (in parallel, each from its first
/// frame in `frames`), then every frame (in parallel). Each check depends only
/// on its own member, so the results are those of checking the frames one by
/// one, in the order of `frames`.
fn design_frames<C: SetCheck>(
    model: &Model,
    kind: MaterialKind,
    frames: &[FrameId],
    single: impl Fn(FrameId) -> C + Sync,
    whole: impl Fn(&SetMember) -> C + Sync,
) -> Vec<C> {
    let index = model.member_set_index();
    let mut firsts: Vec<(MemberSetId, FrameId)> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for &f in frames {
        if let Some(&set) = index.get(&f) {
            if seen.insert(set) {
                firsts.push((set, f));
            }
        }
    }
    let sets: BTreeMap<MemberSetId, Result<(SetMember, C), String>> = firsts
        .into_par_iter()
        .map(|(set, f)| {
            let checked = set_member_of_kind(model, f, kind).expect("frame is in a set").map(|m| {
                let c = whole(&m);
                (m, c)
            });
            (set, checked)
        })
        .collect::<Vec<_>>()
        .into_iter()
        .collect();
    frames
        .par_iter()
        .map(|&f| {
            crate::common::progress::member(|| {
                let Some(set) = index.get(&f) else {
                    return single(f);
                };
                match &sets[set] {
                    Ok((m, c)) => m.for_frame(model, c, f),
                    Err(reason) => {
                        let mut c = single(f);
                        c.notes_mut().push(fallback_note(model, f, reason));
                        c
                    }
                }
            })
        })
        .collect()
}

fn steel_frames(model: &Model) -> Vec<FrameId> {
    model
        .frames
        .iter()
        .filter(|(_, f)| is_steel(model, f))
        .map(|(id, _)| id)
        .collect()
}

/// The AISC 360 edition of the settings (AISC 360-16 unless AISC 360-22 is selected).
fn aisc_spec(settings: &SteelDesignSettings) -> Spec {
    Spec::of(settings.edition()).unwrap_or_default()
}

/// AISC 360 checks (the edition of `settings`) of every steel frame, member
/// sets designed as one member; members in parallel, results in frame order.
pub fn check_model_aisc(
    model: &Model,
    results: &AnalysisResults,
    sources: &[ResultSource],
    settings: &SteelDesignSettings,
) -> Vec<MemberCheck> {
    check_model_aisc_with(model, results, sources, settings, Traces::Keep, aisc_spec(settings))
}

pub(crate) fn check_model_aisc_with(
    model: &Model,
    results: &AnalysisResults,
    sources: &[ResultSource],
    settings: &SteelDesignSettings,
    traces: Traces,
    spec: Spec,
) -> Vec<MemberCheck> {
    check_frames_aisc(model, &steel_frames(model), results, sources, settings, traces, spec)
}

/// EN 1993-1-1 checks of every steel frame, member sets designed as one
/// member; members in parallel, results in frame order.
pub fn check_model_ec3(
    model: &Model,
    results: &AnalysisResults,
    sources: &[ResultSource],
    settings: &Ec3DesignSettings,
) -> Vec<Ec3MemberCheck> {
    check_model_ec3_with(model, results, sources, settings, Traces::Keep)
}

pub(crate) fn check_model_ec3_with(
    model: &Model,
    results: &AnalysisResults,
    sources: &[ResultSource],
    settings: &Ec3DesignSettings,
    traces: Traces,
) -> Vec<Ec3MemberCheck> {
    check_frames_ec3(model, &steel_frames(model), results, sources, settings, traces)
}

/// AISC 360 check (the edition of `settings`) of one frame (its whole set
/// when it is in one).
pub fn check_frame_aisc(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    sources: &[ResultSource],
    settings: &SteelDesignSettings,
) -> MemberCheck {
    check_frame_aisc_with(model, frame, results, sources, settings, Traces::Keep, aisc_spec(settings))
}

pub(crate) fn check_frame_aisc_with(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    sources: &[ResultSource],
    settings: &SteelDesignSettings,
    traces: Traces,
    spec: Spec,
) -> MemberCheck {
    check_frames_aisc(model, &[frame], results, sources, settings, traces, spec).remove(0)
}

/// EN 1993-1-1 check of one frame (its whole set when it is in one).
pub fn check_frame_ec3(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    sources: &[ResultSource],
    settings: &Ec3DesignSettings,
) -> Ec3MemberCheck {
    check_frame_ec3_with(model, frame, results, sources, settings, Traces::Keep)
}

pub(crate) fn check_frame_ec3_with(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    sources: &[ResultSource],
    settings: &Ec3DesignSettings,
    traces: Traces,
) -> Ec3MemberCheck {
    check_frames_ec3(model, &[frame], results, sources, settings, traces).remove(0)
}

fn check_frames_aisc(
    model: &Model,
    frames: &[FrameId],
    results: &AnalysisResults,
    sources: &[ResultSource],
    settings: &SteelDesignSettings,
    traces: Traces,
    spec: Spec,
) -> Vec<MemberCheck> {
    design_frames(
        model,
        MaterialKind::Steel,
        frames,
        |f| crate::steel::aisc360::check::check_frame_with(model, f, results, sources, settings.params_for(f), traces, spec),
        |m| m.check_aisc_with(results, sources, m.params(&settings.overrides, &settings.defaults), traces, spec),
    )
}

fn check_frames_ec3(
    model: &Model,
    frames: &[FrameId],
    results: &AnalysisResults,
    sources: &[ResultSource],
    settings: &Ec3DesignSettings,
    traces: Traces,
) -> Vec<Ec3MemberCheck> {
    design_frames(
        model,
        MaterialKind::Steel,
        frames,
        |f| crate::steel::en1993::check::check_frame_with(model, f, results, sources, settings.params_for(f), traces),
        |m| m.check_ec3_with(results, sources, m.params(&settings.overrides, &settings.defaults), traces),
    )
}

/// Governing ratio and status of one frame (its whole set when it is in
/// one) with the code of `settings`.
pub fn steel_ratio(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    sources: &[ResultSource],
    settings: &SteelDesignSettings,
) -> (crate::CheckStatus, f64) {
    // Only the ratio is needed: no calculation record.
    let checks = (settings.engine().check_frame)(model, frame, results, sources, settings, Traces::Skip);
    checks.status_ratio(0).unwrap_or((crate::CheckStatus::NoResults, 0.0))
}

/// Output stations of a frame for the steel design, as the check sees them:
/// along the whole set for a frame designed with its set.
pub fn steel_frame_result(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
) -> Option<(FrameResult, bool)> {
    match set_member_of(model, frame) {
        Some(Ok(m)) => m.frame_result(results, source, side),
        _ => {
            let (max, min) = results.envelope(source)?;
            let envelope = !std::ptr::eq(max, min);
            let r = match side {
                EnvelopeSide::Max => max,
                EnvelopeSide::Min => min,
            };
            r.frames.get(&frame).map(|fr| (fr.clone(), envelope))
        }
    }
}

/// The steel check record of a frame at one station of
/// [`steel_frame_result`], with the code edition and parameters of `settings`.
pub fn trace_steel_at(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
    index: usize,
    settings: &SteelDesignSettings,
) -> Option<CheckTrace> {
    (settings.engine().trace_at)(model, frame, results, source, side, index, settings)
}

/// [`trace_steel_at`] for AISC 360-16 or AISC 360-22 (`spec`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn trace_aisc_steel_at(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
    index: usize,
    settings: &SteelDesignSettings,
    spec: Spec,
) -> Option<CheckTrace> {
    match set_member_of(model, frame) {
        Some(Ok(m)) => m.trace_aisc_at_in(
            model,
            results,
            source,
            side,
            index,
            m.params(&settings.overrides, &settings.defaults),
            spec,
        ),
        _ => crate::steel::aisc360::check::trace_frame_at_in(
            model,
            frame,
            results,
            source,
            side,
            index,
            settings.params_for(frame),
            spec,
        ),
    }
}

/// [`trace_steel_at`] for EN 1993-1-1:2005.
pub(crate) fn trace_ec3_steel_at(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
    index: usize,
    settings: &SteelDesignSettings,
) -> Option<CheckTrace> {
    match set_member_of(model, frame) {
        Some(Ok(m)) => m.trace_ec3_at(
            model,
            results,
            source,
            side,
            index,
            m.params(&settings.ec3.overrides, &settings.ec3.defaults),
        ),
        _ => crate::steel::en1993::check::trace_frame_at(
            model,
            frame,
            results,
            source,
            side,
            index,
            settings.ec3.params_for(frame),
        ),
    }
}

// ---- concrete ------------------------------------------------------------------------------

/// Frames of `model` whose section material is concrete, in frame order.
pub(crate) fn concrete_frames(model: &Model) -> Vec<FrameId> {
    model
        .frames
        .iter()
        .filter(|(_, f)| model.sections.get(f.section).and_then(|s| model.materials.get(s.material)).is_some_and(|m| m.kind == MaterialKind::Concrete))
        .map(|(id, _)| id)
        .collect()
}

/// ACI 318-19 design of `frames`, member sets designed as one member
/// (unbraced lengths, span moments and the flange of T-beams over the whole
/// set); members in parallel, results in the order of `frames`.
pub(crate) fn design_concrete_frames_aci(
    model: &Model,
    frames: &[FrameId],
    results: &AnalysisResults,
    sources: &[ResultSource],
    settings: &ConcreteDesignSettings,
    traces: Traces,
) -> Vec<ConcreteDesign> {
    design_frames(
        model,
        MaterialKind::Concrete,
        frames,
        |f| crate::concrete::aci318::check::design_frame_with(model, f, results, sources, settings.params_for(f), traces, Some(settings)),
        |m| m.design_aci_with(results, sources, m.params(&settings.overrides, &settings.defaults), traces),
    )
}

/// EN 1992-1-1 design of `frames`, member sets designed as one member.
pub(crate) fn design_concrete_frames_ec2(
    model: &Model,
    frames: &[FrameId],
    results: &AnalysisResults,
    sources: &[ResultSource],
    settings: &ConcreteDesignSettings,
    traces: Traces,
) -> Vec<Ec2Design> {
    design_frames(
        model,
        MaterialKind::Concrete,
        frames,
        |f| crate::concrete::en1992::check::design_frame_with(model, f, results, sources, settings.params_for(f), &settings.ec2, traces),
        |m| m.design_ec2_with(results, sources, m.params(&settings.overrides, &settings.defaults), &settings.ec2, traces),
    )
}

/// Output stations of a frame for the concrete design, as the design sees
/// them: along the whole set for a frame designed with its member set.
pub fn concrete_frame_result(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
) -> Option<(FrameResult, bool)> {
    match set_member_of_kind(model, frame, MaterialKind::Concrete) {
        Some(Ok(m)) => m.frame_result(results, source, side),
        _ => {
            let (max, min) = results.envelope(source)?;
            let envelope = !std::ptr::eq(max, min);
            let r = match side {
                EnvelopeSide::Max => max,
                EnvelopeSide::Min => min,
            };
            r.frames.get(&frame).map(|fr| (fr.clone(), envelope))
        }
    }
}

/// ACI 318-19 record of a frame at station `index` of [`concrete_frame_result`].
pub(crate) fn trace_aci_concrete_at(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
    index: usize,
    settings: &ConcreteDesignSettings,
) -> Option<CheckTrace> {
    match set_member_of_kind(model, frame, MaterialKind::Concrete) {
        Some(Ok(m)) => m.trace_aci_concrete_at(model, results, source, side, index, m.params(&settings.overrides, &settings.defaults)),
        _ => crate::concrete::aci318::trace::trace_frame_at_with(model, frame, results, source, side, index, settings.params_for(frame), Some(settings)),
    }
}

/// EN 1992-1-1 record of a frame at station `index` of [`concrete_frame_result`].
pub(crate) fn trace_ec2_concrete_at(
    model: &Model,
    frame: FrameId,
    results: &AnalysisResults,
    source: ResultSource,
    side: EnvelopeSide,
    index: usize,
    settings: &ConcreteDesignSettings,
) -> Option<CheckTrace> {
    match set_member_of_kind(model, frame, MaterialKind::Concrete) {
        Some(Ok(m)) => m.trace_ec2_concrete_at(model, results, source, side, index, m.params(&settings.overrides, &settings.defaults), &settings.ec2),
        _ => crate::concrete::en1992::trace::trace_frame_at(model, frame, results, source, side, index, settings.params_for(frame), &settings.ec2),
    }
}
