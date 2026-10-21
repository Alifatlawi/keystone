//! The report of a session: the chapters the report settings switch on,
//! in their order, filled from the model, the analysis results and the
//! valid design runs.
//!
//! Inputs come from where the app gets them, so the report shows the same
//! numbers: the design criteria record ([`keystone_session::review::basis`])
//! for codes, units, materials, sections, loads, cases and combinations;
//! [`keystone_io::tables::results`] in the on-screen style for result
//! tables; [`keystone_session::review::balance`] for Σ loads = Σ reactions;
//! the design runs' member rows for the design summaries.

mod compliance;
mod design;
mod diagrams;
mod figure;
mod model_data;
mod results;
mod sheets;

use crate::doc::{Block, Chapter, Cover, PageSetup, Report};
use keystone_core::{AxisNaming, ChapterKind, ChapterSettings, Model, Named, ReportSettings, UnitSystem};
use keystone_session::Session;
use keystone_session::review::DesignBasis;
use keystone_solver::AnalysisResults;
use std::collections::BTreeSet;

/// What the builder needs besides the session and the settings.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BuildOptions {
    /// The date printed in the footer and on the cover when the project
    /// information has none (YYYY-MM-DD; [`crate::today`] by default).
    pub printed: String,
}

/// Everything a chapter builder reads.
pub(crate) struct Ctx<'a> {
    pub session: &'a Session,
    pub model: &'a Model,
    pub units: UnitSystem,
    pub naming: AxisNaming,
    pub results: Option<&'a AnalysisResults>,
    basis: std::cell::OnceCell<DesignBasis>,
}

impl<'a> Ctx<'a> {
    fn new(session: &'a Session) -> Self {
        let model = &session.model;
        Self {
            session,
            model,
            units: model.display_units,
            naming: model.standards.as_ref().map_or(AxisNaming::Sap, |s| s.axis_naming),
            results: session.results.as_deref(),
            basis: std::cell::OnceCell::new(),
        }
    }

    /// The design criteria record (built once).
    pub fn basis(&self) -> &DesignBasis {
        self.basis.get_or_init(|| self.session.design_basis())
    }

    /// A display value of `q` from SI, with the model's decimals.
    pub fn fmt(&self, q: keystone_core::Quantity, si: f64) -> String {
        self.units.format(q, si)
    }

    /// The unit label of `q` ("kN", "mm").
    pub fn unit(&self, q: keystone_core::Quantity) -> String {
        pretty_unit(&self.units.label(q))
    }

    /// The object names of the chapter's group, or `None` for every object
    /// (also when the group was deleted; then `note` says so).
    pub fn group_filter(&self, ch: &ChapterSettings, chapter: &mut Chapter) -> Option<GroupFilter> {
        let id = ch.group?;
        match self.model.groups.get(id) {
            Some(g) => {
                chapter.note(format!("Limited to the objects of group {}.", g.name()));
                Some(GroupFilter {
                    joints: g.objects.joints.iter().filter_map(|j| self.model.joints.get(*j).map(|x| x.name().to_string())).collect(),
                    frames: g.objects.frames.iter().filter_map(|f| self.model.frames.get(*f).map(|x| x.name().to_string())).collect(),
                    frame_ids: g.objects.frames.clone(),
                    joint_ids: g.objects.joints.clone(),
                })
            }
            None => {
                chapter.note("The group chosen for this chapter no longer exists: every object is printed.");
                None
            }
        }
    }
}

/// The objects a chapter is limited to.
pub(crate) struct GroupFilter {
    pub joints: BTreeSet<String>,
    pub frames: BTreeSet<String>,
    pub joint_ids: BTreeSet<keystone_core::JointId>,
    pub frame_ids: BTreeSet<keystone_core::FrameId>,
}

/// The report of `session` with `settings` (normally
/// [`Model::report_settings`]).
pub fn build_report(session: &Session, settings: &ReportSettings, opts: &BuildOptions) -> Report {
    let ctx = Ctx::new(session);
    let model = ctx.model;
    let settings = settings.normalized();
    let printed = if opts.printed.is_empty() { crate::today() } else { opts.printed.clone() };
    let project = model.project.clone().unwrap_or_default();
    let title = "Structural analysis report".to_string();
    let file = session.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());

    let header_left = if project.name.is_empty() { model.title.clone() } else { project.name.clone() };
    let mut right = Vec::new();
    if !project.number.is_empty() {
        right.push(format!("Project {}", project.number));
    }
    if !project.revision.is_empty() {
        right.push(format!("Rev. {}", project.revision));
    }
    if right.is_empty() {
        right.push(title.clone());
    }
    let footer_left = match &file {
        Some(f) => format!("{f} · printed {printed} · Keystone"),
        None => format!("Printed {printed} · Keystone"),
    };

    let mut report = Report {
        title: title.clone(),
        header_left,
        header_right: right.join(" · "),
        footer_left,
        author: project.engineer.clone(),
        page: PageSetup::new(settings.page_points()),
        cover: None,
        contents: false,
        chapters: Vec::new(),
    };

    for ch in settings.chapters.iter().filter(|c| c.include) {
        match ch.kind {
            ChapterKind::Cover => report.cover = Some(cover(&ctx, &title, &printed, file.as_deref())),
            ChapterKind::Contents => report.contents = true,
            kind => {
                if let Some(c) = chapter(&ctx, kind, ch) {
                    report.chapters.push(c);
                }
            }
        }
    }
    report
}

/// One chapter, or `None` when it has nothing to say for this model (a
/// design chapter of a model without members of that material, modal
/// results without a modal case).
fn chapter(ctx: &Ctx, kind: ChapterKind, ch: &ChapterSettings) -> Option<Chapter> {
    let mut c = Chapter::new(kind.label());
    // Chapters printed from results say so first when the results are out of date.
    let state = ctx.session.results_state();
    if matches!(kind.part(), keystone_core::ReportPart::Results | keystone_core::ReportPart::Checks | keystone_core::ReportPart::Design)
        && matches!(state, keystone_session::freshness::ResultsState::OutOfDate { .. })
    {
        c.note(format!("Results out of date. {}", state.explanation()));
    }
    match kind {
        ChapterKind::Cover | ChapterKind::Contents => return None,
        ChapterKind::ProjectInfo => project_info(ctx, &mut c),
        ChapterKind::DesignBasis => model_data::design_basis(ctx, &mut c),
        ChapterKind::ModelSummary => model_data::summary(ctx, &mut c),
        ChapterKind::Materials => model_data::basis_section(ctx, &mut c, "Materials"),
        ChapterKind::Sections => model_data::sections(ctx, &mut c),
        ChapterKind::Supports => model_data::supports(ctx, ch, &mut c),
        ChapterKind::LoadPatterns => model_data::load_patterns(ctx, &mut c),
        ChapterKind::LoadCases => model_data::basis_section(ctx, &mut c, "Load cases"),
        ChapterKind::Combinations => model_data::basis_section(ctx, &mut c, "Load combinations"),
        ChapterKind::AnalysisSummary => results::summary(ctx, ch, &mut c),
        ChapterKind::Reactions => results::reactions(ctx, ch, &mut c),
        ChapterKind::Displacements => results::displacements(ctx, ch, &mut c),
        ChapterKind::MemberForces => results::member_forces(ctx, ch, &mut c),
        ChapterKind::ResultDiagrams => diagrams::chapter(ctx, ch, &mut c),
        ChapterKind::Compliance => compliance::chapter(ctx, &mut c),
        ChapterKind::CheckSheets => {
            if !sheets::chapter(ctx, ch, &mut c) {
                return None;
            }
        }
        ChapterKind::Modal => {
            if !results::modal(ctx, &mut c) {
                return None;
            }
        }
        ChapterKind::SteelDesign => {
            if !design::summary(ctx, keystone_session::DesignKind::Steel, ch, &mut c) {
                return None;
            }
        }
        ChapterKind::ConcreteDesign => {
            if !design::summary(ctx, keystone_session::DesignKind::Concrete, ch, &mut c) {
                return None;
            }
        }
    }
    if c.blocks.is_empty() {
        c.note("Nothing to report for this model.");
    }
    Some(c)
}

fn cover(ctx: &Ctx, title: &str, printed: &str, file: Option<&str>) -> Cover {
    let model = ctx.model;
    let p = model.project.clone().unwrap_or_default();
    let mut fields = Vec::new();
    for (label, value) in p.fields() {
        if label == "Notes" || label == "Engineer" || label == "Checked by" {
            continue;
        }
        if label == "Date" {
            fields.push(("Date".to_string(), if value.is_empty() { printed.to_string() } else { value.to_string() }));
        } else if !value.is_empty() {
            fields.push((label.to_string(), value.to_string()));
        }
    }
    fields.push(("Model".to_string(), model.title.clone()));
    if let Some(f) = file {
        fields.push(("Model file".to_string(), f.to_string()));
    }
    if let Some(s) = &model.standards {
        fields.push(("Standards".to_string(), s.summary()));
    }
    // Whether the results printed describe this model state.
    let state = ctx.session.results_state();
    let mut status = state.badge().to_string();
    for kind in keystone_session::DesignKind::ALL {
        if ctx.session.design_state(kind) == keystone_session::freshness::DesignState::OutOfDate {
            status.push_str(&format!("; {} design out of date", kind.noun()));
        }
    }
    fields.push(("Analysis results".to_string(), status));
    Cover {
        title: title.to_string(),
        subtitle: if p.name.is_empty() { model.title.clone() } else { p.name.clone() },
        fields,
        notes: p.notes.clone(),
        sign_off: vec![("Prepared by".to_string(), p.engineer.clone()), ("Checked by".to_string(), p.checker.clone())],
    }
}

fn project_info(ctx: &Ctx, c: &mut Chapter) {
    let model = ctx.model;
    match &model.project {
        Some(p) => {
            let rows: Vec<(String, String)> =
                p.fields().into_iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_string(), v.to_string())).collect();
            c.key_values(rows);
        }
        None => {
            c.note("No project information is entered yet (File › Project information…).");
        }
    }
    c.key_values(vec![("Model".to_string(), model.title.clone()), ("Display units".to_string(), ctx.units.to_string())]);
}

/// Unit labels with superscript powers ("cm^4" → "cm⁴"): the app writes
/// some powers with a caret because its screen font lacks the glyphs; the
/// report font has them.
pub(crate) fn pretty_unit(s: &str) -> String {
    s.replace("^2", "²").replace("^3", "³").replace("^4", "⁴").replace("^6", "⁶")
}

/// A long comma-separated list (design combinations) shortened to its
/// first items and the count, with where the full list is.
pub(crate) fn shorten_list(value: &str, full_list_in: &str) -> String {
    let items: Vec<&str> = value.split(", ").collect();
    if value.chars().count() <= 300 || items.len() <= 8 {
        return value.to_string();
    }
    format!("{}, … ({} in all; {full_list_in})", items[..6].join(", "), items.len())
}

/// Text lines of the design criteria record as blocks: "label: value"
/// lines as a label/value block, other lines as paragraphs.
pub(crate) fn lines_to_blocks(lines: &[String]) -> Vec<Block> {
    let mut out = Vec::new();
    let mut kv: Vec<(String, String)> = Vec::new();
    let flush = |kv: &mut Vec<(String, String)>, out: &mut Vec<Block>| {
        if !kv.is_empty() {
            out.push(Block::KeyValues(std::mem::take(kv)));
        }
    };
    for line in lines {
        match line.split_once(": ") {
            Some((k, v)) if k.chars().count() <= 40 && !k.contains('.') => kv.push((k.to_string(), v.to_string())),
            _ => {
                flush(&mut kv, &mut out);
                out.push(Block::Paragraph(line.clone()));
            }
        }
    }
    flush(&mut kv, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_lines_become_key_values() {
        let lines = vec!["Steel design: AISC 360-16".to_string(), "Concrete design: ACI 318-19".into(), "Frames are modelled as line elements.".into()];
        let blocks = lines_to_blocks(&lines);
        assert_eq!(blocks.len(), 2);
        assert!(matches!(&blocks[0], Block::KeyValues(kv) if kv.len() == 2 && kv[1].1 == "ACI 318-19"));
        assert!(matches!(&blocks[1], Block::Paragraph(_)));
    }
}
