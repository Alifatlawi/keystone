//! The "Result diagrams" chapter: for each chosen load case or combination
//! a drawing of the deformed shape and one of the bending moment M3, made
//! from the model and its results in the view the model drawing uses
//! (elevation, plan or isometric). They are drawn again whenever the report
//! is built, so they always show the current results.
//!
//! Moments are drawn on the tension side (as the app draws them: positive
//! M3 on the −2 side), scaled so the largest value is 8 % of the model's
//! size, with the largest and smallest values labelled; members are drawn
//! deflected through their stations, scaled so the largest displacement is
//! 6 % of the model's size.

use super::Ctx;
use super::figure::{View, view_of};
use crate::doc::{Chapter, Figure, FigureLabel, FigureLine};
use keystone_core::model::axes::frame_axes;
use keystone_core::{ChapterSettings, FrameId, LoadCaseKind, Model, PatternType, Quantity, ResultSource};
use keystone_io::tables::results as io;
use keystone_solver::{AnalysisResults, StaticResult};

const BASE: [u8; 3] = [175, 185, 198];
const SHAPE: [u8; 3] = [24, 72, 120];
const POSITIVE: [u8; 3] = [30, 90, 170];
const NEGATIVE: [u8; 3] = [190, 50, 40];
/// Most cases and combinations drawn.
pub(crate) const MAX_SOURCES: usize = 8;

/// The sources drawn by default: the first case with dead load, the first
/// with earthquake load and the first with wind load (or the first case).
pub(crate) fn default_sources(model: &Model, results: &AnalysisResults) -> Vec<ResultSource> {
    let all = io::static_sources(model, results);
    let has = |src: ResultSource, kind: PatternType| match src {
        ResultSource::Case(id) => match model.cases.get(id).map(|c| &c.kind) {
            Some(LoadCaseKind::LinearStatic { loads, .. }) => loads.iter().any(|l| model.patterns.get(l.pattern).is_some_and(|p| p.kind == kind)),
            _ => false,
        },
        ResultSource::Combo(_) => false,
    };
    let mut out = Vec::new();
    for kind in [PatternType::Dead, PatternType::Quake, PatternType::Wind] {
        if let Some((s, _)) = all.iter().find(|(s, _)| has(*s, kind)) {
            if !out.contains(s) {
                out.push(*s);
            }
        }
    }
    if out.is_empty() {
        out.extend(all.first().map(|(s, _)| *s));
    }
    out
}

fn size_of(model: &Model) -> f64 {
    let (lo, hi) = model.bounds();
    keystone_core::distance(lo, hi).max(1e-6)
}

/// The frame's undeformed lines in the view.
fn base_lines(model: &Model, view: View, fig: &mut Figure) {
    for (id, _) in model.frames.iter() {
        for w in model.frame_points(id).windows(2) {
            fig.lines.push(FigureLine { a: view.project(w[0]), b: view.project(w[1]), width: 0.5, color: BASE });
        }
    }
    for (_, a) in model.areas.iter() {
        let pts: Vec<[f64; 2]> = a.joints.iter().filter_map(|j| model.joints.get(*j)).map(|j| view.project(j.position)).collect();
        for k in 0..pts.len() {
            fig.lines.push(FigureLine { a: pts[k], b: pts[(k + 1) % pts.len()], width: 0.3, color: BASE });
        }
    }
}

/// Deformed shape of one result side.
pub(crate) fn deformed(ctx: &Ctx, r: &StaticResult, name: &str) -> Option<Figure> {
    let model = ctx.model;
    let view = view_of(model);
    let len = |d: &[f64]| (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let joint_peak = r.displacements.values().map(|d| len(d)).fold(0.0, f64::max);
    // The largest deflection along a member, with where it is.
    let member_peak = r
        .frames
        .iter()
        .flat_map(|(id, fr)| fr.stations.iter().zip(&fr.deflections).map(move |(&x, d)| (len(d), *id, x, *d)))
        .max_by(|a, b| a.0.total_cmp(&b.0));
    let peak = joint_peak.max(member_peak.map_or(0.0, |m| m.0));
    if !(peak > 0.0) {
        return None;
    }
    let scale = 0.06 * size_of(model) / peak;
    let mut fig = Figure { max_height: 0.4, ..Default::default() };
    base_lines(model, view, &mut fig);
    let moved = |p: [f64; 3], d: [f64; 3]| view.project([p[0] + scale * d[0], p[1] + scale * d[1], p[2] + scale * d[2]]);
    for (id, _) in model.frames.iter() {
        let Some(fr) = r.frames.get(&id) else { continue };
        let pts: Vec<[f64; 2]> = fr.stations.iter().zip(&fr.deflections).map(|(&x, d)| moved(model.frame_point_at(id, x).0, *d)).collect();
        for w in pts.windows(2) {
            fig.lines.push(FigureLine { a: w[0], b: w[1], width: 1.0, color: SHAPE });
        }
    }
    for (_, a) in model.areas.iter() {
        let pts: Vec<[f64; 2]> = a
            .joints
            .iter()
            .filter_map(|j| Some(moved(model.joints.get(*j)?.position, r.displacements.get(j).map_or([0.0; 3], |d| [d[0], d[1], d[2]]))))
            .collect();
        for k in 0..pts.len() {
            fig.lines.push(FigureLine { a: pts[k], b: pts[(k + 1) % pts.len()], width: 0.6, color: SHAPE });
        }
    }
    // The joint that moves most, labelled with its displacement.
    let text = format!("{} {}", ctx.fmt(Quantity::Displacement, peak), ctx.unit(Quantity::Displacement));
    let at = match member_peak.filter(|m| m.0 > joint_peak) {
        Some((_, id, x, d)) => {
            fig.labels.push(FigureLabel { at: moved(model.frame_point_at(id, x).0, d), text: text.clone(), color: SHAPE });
            format!("{} {}", ctx.naming.object("frame"), model.frames.name_of(id))
        }
        None => {
            let most = r.displacements.iter().max_by(|a, b| len(a.1).total_cmp(&len(b.1)));
            match most.and_then(|(j, d)| Some((j, d, model.joints.get(*j)?))) {
                Some((j, d, joint)) => {
                    fig.labels.push(FigureLabel { at: moved(joint.position, [d[0], d[1], d[2]]), text: text.clone(), color: SHAPE });
                    format!("joint {}", model.joints.name_of(*j))
                }
                None => "-".into(),
            }
        }
    };
    fig.caption = format!("Deformed shape, {name} ({}; largest displacement {text} at {at}, drawn × {})", view.label(), fmt_scale(scale));
    Some(fig)
}

/// A drawing scale with three significant digits ("× 152", "× 2.35").
fn fmt_scale(s: f64) -> String {
    if s >= 100.0 { format!("{s:.0}") } else if s >= 10.0 { format!("{s:.1}") } else { format!("{:.3}", s).trim_end_matches('0').trim_end_matches('.').to_string() }
}

/// Local axis 2 of frame `id` at distance `x` (its segment's on a curved frame).
fn axis2_at(model: &Model, id: FrameId, x: f64) -> Option<[f64; 3]> {
    let segs = model.frame_segments(id);
    let (_, k) = model.frame_point_at(id, x);
    let (a, b, angle) = segs.get(k.min(segs.len().saturating_sub(1)))?;
    frame_axes(*a, *b, *angle).map(|ax| ax[1])
}

/// Bending moment M3 of one or two result sides (an envelope's maximum and minimum).
pub(crate) fn moments(ctx: &Ctx, sides: &[&StaticResult], name: &str) -> Option<Figure> {
    let model = ctx.model;
    let view = view_of(model);
    let peak = sides.iter().flat_map(|r| r.frames.values()).flat_map(|f| f.forces.iter().map(|v| v[5].abs())).fold(0.0, f64::max);
    let noise = keystone_io::tables::results::FORCE_NOISE_ABS * keystone_core::Quantity::Moment.si_per_unit(&ctx.units);
    if !(peak > noise) {
        return None;
    }
    let scale = 0.08 * size_of(model) / peak;
    let mut fig = Figure { max_height: 0.4, ..Default::default() };
    base_lines(model, view, &mut fig);
    let mut extremes: Vec<(f64, [f64; 2])> = Vec::new();
    for r in sides {
        for (id, _) in model.frames.iter() {
            let Some(fr) = r.frames.get(&id) else { continue };
            let mut tips = Vec::new();
            for (&x, f) in fr.stations.iter().zip(&fr.forces) {
                let Some(e2) = axis2_at(model, id, x) else { continue };
                let p = model.frame_point_at(id, x).0;
                // Tension side: positive M3 on the −2 side.
                let off = -f[5] * scale;
                let tip = view.project([p[0] + off * e2[0], p[1] + off * e2[1], p[2] + off * e2[2]]);
                let base = view.project(p);
                let color = if f[5] >= 0.0 { POSITIVE } else { NEGATIVE };
                fig.lines.push(FigureLine { a: base, b: tip, width: 0.3, color });
                tips.push((tip, f[5], color));
                extremes.push((f[5], tip));
            }
            for w in tips.windows(2) {
                fig.lines.push(FigureLine { a: w[0].0, b: w[1].0, width: 0.8, color: if w[0].1 + w[1].1 >= 0.0 { POSITIVE } else { NEGATIVE } });
            }
        }
    }
    let label = |v: f64| format!("{} {}", ctx.fmt(Quantity::Moment, v), ctx.unit(Quantity::Moment));
    let max = extremes.iter().copied().max_by(|a, b| a.0.total_cmp(&b.0));
    let min = extremes.iter().copied().min_by(|a, b| a.0.total_cmp(&b.0));
    for (v, at) in [max, min].into_iter().flatten() {
        if v.abs() > noise && !fig.labels.iter().any(|l| l.at == at) {
            fig.labels.push(FigureLabel { at, text: label(v), color: if v >= 0.0 { POSITIVE } else { NEGATIVE } });
        }
    }
    fig.caption = format!(
        "Bending moment M3, {name} ({}; drawn on the tension side; largest {}, smallest {})",
        view.label(),
        max.map_or("-".into(), |m| label(m.0)),
        min.map_or("-".into(), |m| label(m.0))
    );
    Some(fig)
}

pub(crate) fn chapter(ctx: &Ctx, ch: &ChapterSettings, c: &mut Chapter) {
    let Some(results) = ctx.results else {
        c.note("No analysis results: run the analysis before printing the report to include this chapter's drawings.");
        return;
    };
    if ctx.model.frames.is_empty() && ctx.model.areas.is_empty() {
        return;
    }
    let all = io::static_sources(ctx.model, results);
    let chosen: Vec<ResultSource> = match &ch.sources {
        Some(s) => all.iter().map(|(x, _)| *x).filter(|x| s.contains(x)).collect(),
        None => default_sources(ctx.model, results),
    };
    if chosen.is_empty() {
        c.note("No load case or combination with results is chosen for this chapter.");
        return;
    }
    if ch.sources.is_none() {
        c.note("Drawn for the first dead, earthquake and wind cases; choose the cases and combinations in the report window.");
    }
    if chosen.len() > MAX_SOURCES {
        c.note(format!("The first {MAX_SOURCES} of {} chosen cases and combinations are drawn.", chosen.len()));
    }
    for src in chosen.into_iter().take(MAX_SOURCES) {
        let name = ctx.model.source_name(src).to_string();
        let Some((max, min)) = results.envelope(src) else { continue };
        let envelope = results.is_envelope(src);
        c.heading(name.clone());
        let mut any = false;
        if let Some(f) = deformed(ctx, max, &if envelope { format!("{name} (maximum)") } else { name.clone() }) {
            c.blocks.push(crate::doc::Block::Figure(f));
            any = true;
        }
        let sides: Vec<&StaticResult> = if envelope { vec![max, min] } else { vec![max] };
        if let Some(f) = moments(ctx, &sides, &name) {
            c.blocks.push(crate::doc::Block::Figure(f));
            any = true;
        }
        if !any {
            c.note("No displacement and no bending moment in this case.");
        }
    }
}
