//! Design results in the model windows: frame colours by demand/capacity
//! ratio (shared by the solid and wireframe views), the legend and the ratio
//! or required-steel labels.

use super::{DesignKind, MemberRow, RowKind, display_active, valid_run};
use keystone_render::mesh_builder::{ColorOverride, pack_rgba};
use crate::colours::{DesignStatus, RatioScheme, ratio_rgb as ratio_rgb_in, status_rgb};
use crate::state::State;
use eframe::egui::{self, Color32, FontId, Mesh, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};
use keystone_core::units::LengthUnit;
use keystone_core::{FrameId, UnitSystem};
use keystone_design::CheckStatus;
use keystone_design::common::serviceability::{DriftCheck, MemberDeflection};
use std::collections::HashMap;
use std::sync::Arc;

/// Colour of members outside the implemented scope.
pub const NOT_SUPPORTED: [u8; 3] = [128, 128, 132];
/// Colour of members the shown designs do not cover (other material, no results).
pub const NOT_DESIGNED: [u8; 3] = [78, 84, 96];

const BLUE: [f32; 3] = [45.0, 95.0, 220.0];
const CYAN: [f32; 3] = [40.0, 190.0, 225.0];
const GREEN: [f32; 3] = [60.0, 185.0, 85.0];
const YELLOW: [f32; 3] = [232.0, 214.0, 48.0];
const ORANGE_LO: [f32; 3] = [250.0, 168.0, 40.0];
const ORANGE_HI: [f32; 3] = [240.0, 118.0, 30.0];
const RED: [u8; 3] = [222, 38, 38];

fn mix(a: [f32; 3], b: [f32; 3], t: f64) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0) as f32;
    std::array::from_fn(|i| (a[i] + (b[i] - a[i]) * t).round() as u8)
}

/// Colour of a demand/capacity ratio: 0–0.5 cool (blue to cyan), 0.5–0.9
/// green to yellow, 0.9–1.0 orange, above 1.0 red.
pub fn ratio_rgb(r: f64) -> [u8; 3] {
    if !r.is_finite() || r > 1.0 {
        RED
    } else if r < 0.5 {
        mix(BLUE, CYAN, r.max(0.0) / 0.5)
    } else if r < 0.9 {
        mix(GREEN, YELLOW, (r - 0.5) / 0.4)
    } else {
        mix(ORANGE_LO, ORANGE_HI, (r - 0.9) / 0.1)
    }
}

/// Colour of a design row.
pub fn row_rgb(row: &MemberRow) -> [u8; 3] {
    match (&row.status, row.color_ratio) {
        (CheckStatus::Overstressed, r) => ratio_rgb(r.unwrap_or(f64::INFINITY).max(1.0 + 1e-9)),
        (CheckStatus::Pass, Some(r)) => ratio_rgb(r),
        (CheckStatus::Pass, None) => ratio_rgb(0.0),
        (CheckStatus::NotSupported(_), _) => NOT_SUPPORTED,
        (CheckStatus::NoResults, _) => NOT_DESIGNED,
    }
}

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Design status of a row (fail, near the limit, pass, not supported, not designed).
pub fn row_status(row: &MemberRow) -> DesignStatus {
    match row.status {
        CheckStatus::Overstressed => DesignStatus::Fail,
        CheckStatus::Pass => DesignStatus::of_ratio(Some(row.color_ratio.unwrap_or(0.0))),
        CheckStatus::NotSupported(_) => DesignStatus::NotSupported,
        CheckStatus::NoResults => DesignStatus::NotDesigned,
    }
}

/// Colour of a design row as the model windows show it: the colour of its
/// ratio, or of its status in the status view, in the chosen colours.
pub fn row_colour(state: &State, row: &MemberRow) -> [u8; 3] {
    let scheme = state.colours.ratio;
    if state.design_ui.display.by_status {
        return status_rgb(scheme, row_status(row));
    }
    match (&row.status, row.color_ratio) {
        (CheckStatus::Overstressed, r) => ratio_rgb_in(scheme, r.unwrap_or(f64::INFINITY).max(1.0 + 1e-9)),
        (CheckStatus::Pass, r) => ratio_rgb_in(scheme, r.unwrap_or(0.0)),
        (CheckStatus::NotSupported(_), _) => NOT_SUPPORTED,
        (CheckStatus::NoResults, _) => NOT_DESIGNED,
    }
}

fn colors_key(state: &State) -> (u64, u64, bool, bool, bool) {
    let d = &state.design_ui;
    let defl = &d.service.deflection;
    let drift = &d.service.drift;
    let rev = state.design.rev
        ^ defl.rev.rotate_left(17)
        ^ (super::service::deflection_shown(state) as u64).rotate_left(63)
        ^ drift.rev.rotate_left(29)
        ^ (super::service::drift_shown(state) as u64).rotate_left(62)
        ^ (state.colours.ratio as u64 + 1).rotate_left(41)
        ^ (d.display.by_status as u64).rotate_left(44);
    (rev, state.results_rev, d.display.steel, d.display.concrete, display_active(state))
}

/// Colour of a deflection check.
fn deflection_rgb(scheme: RatioScheme, c: &MemberDeflection) -> [u8; 3] {
    match c.status {
        CheckStatus::Pass | CheckStatus::Overstressed => ratio_rgb_in(scheme, c.ratio),
        CheckStatus::NotSupported(_) => NOT_SUPPORTED,
        CheckStatus::NoResults => NOT_DESIGNED,
    }
}

/// Drift utilisation of the columns: each steeply inclined frame takes the
/// largest utilisation (over cases, steps and directions) of the storey it lies in.
pub fn drift_frame_ratios(model: &keystone_core::Model, check: &DriftCheck) -> HashMap<FrameId, f64> {
    // Storeys are repeated per output case and step: keep the worst per level pair.
    let mut storeys: Vec<(f64, f64, f64)> = Vec::new();
    for s in &check.storeys {
        match storeys.iter_mut().find(|t| (t.0 - s.z_bottom).abs() < 1e-9 && (t.1 - s.z_top).abs() < 1e-9) {
            Some(t) => t.2 = t.2.max(s.ratio),
            None => storeys.push((s.z_bottom, s.z_top, s.ratio)),
        }
    }
    let mut out = HashMap::new();
    for id in model.frames.ids() {
        let (a, b) = model.frame_endpoints(id);
        let len = keystone_core::distance(a, b);
        if len <= 0.0 || (b[2] - a[2]).abs() / len < 0.7 {
            continue;
        }
        let (lo, hi) = (a[2].min(b[2]), a[2].max(b[2]));
        // The storey containing the column's middle.
        let mid = 0.5 * (lo + hi);
        if let Some(t) = storeys.iter().find(|t| mid > t.0 && mid < t.1) {
            out.insert(id, t.2);
        }
    }
    out
}

fn build_colors(state: &State) -> ColorOverride {
    let mut frames = HashMap::new();
    let scheme = state.colours.ratio;
    if let Some(check) = super::service::drift_check(state).filter(|_| super::service::drift_shown(state)) {
        for (f, r) in drift_frame_ratios(&state.model, check) {
            let [r, g, b] = ratio_rgb_in(scheme, r);
            frames.insert(f, pack_rgba(r, g, b, 255));
        }
    }
    if let Some(checks) = super::service::deflections(state).filter(|_| super::service::deflection_shown(state)) {
        for c in checks {
            let [r, g, b] = deflection_rgb(scheme, c);
            frames.insert(c.frame, pack_rgba(r, g, b, 255));
        }
    }
    for kind in DesignKind::ALL {
        if !state.design_ui.shown(kind) {
            continue;
        }
        if let Some(run) = valid_run(state, kind) {
            for row in &run.rows {
                let [r, g, b] = row_colour(state, row);
                frames.insert(row.frame, pack_rgba(r, g, b, 255));
            }
        }
    }
    let [r, g, b] = NOT_DESIGNED;
    let key = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        colors_key(state).hash(&mut h);
        h.finish()
    };
    ColorOverride { key, frames, other: pack_rgba(r, g, b, 255), ..Default::default() }
}

/// Keeps the cached frame colours in step with the runs and the display.
pub(crate) fn update_colors(state: &mut State) {
    let key = colors_key(state);
    if state.design_ui.colors_key == Some(key) {
        return;
    }
    state.design_ui.colors_key = Some(key);
    state.design_ui.colors = key.4.then(|| Arc::new(build_colors(state)));
}

/// Frame colours while design ratios are shown (`None` otherwise).
pub fn current_colors(state: &State) -> Option<Arc<ColorOverride>> {
    if !display_active(state) {
        return None;
    }
    match (&state.design_ui.colors, state.design_ui.colors_key) {
        (Some(c), Some(k)) if k == colors_key(state) => Some(c.clone()),
        // Changed earlier in this frame: build once without caching.
        _ => Some(Arc::new(build_colors(state))),
    }
}

/// Wireframe colour of a frame while design ratios are shown.
pub fn frame_color(state: &State, id: FrameId) -> Option<Color32> {
    let colors = current_colors(state)?;
    let c = colors.frames.get(&id).copied().unwrap_or(colors.other);
    let [r, g, b, _] = c.to_le_bytes();
    Some(Color32::from_rgb(r, g, b))
}

/// Reinforcement area in the customary unit of the display length unit
/// (mm² for metric units, in² for imperial ones).
pub fn rebar_area(units: &UnitSystem, si: f64) -> (f64, &'static str) {
    match units.length {
        LengthUnit::In | LengthUnit::Ft => (si / 0.0254f64.powi(2), "in²"),
        LengthUnit::Cm => (si * 1.0e4, "cm²"),
        _ => (si * 1.0e6, "mm²"),
    }
}

/// Shear reinforcement Av/s in the customary unit (mm²/m, cm²/m or in²/ft).
pub fn rebar_area_per_length(units: &UnitSystem, si: f64) -> (f64, &'static str) {
    match units.length {
        LengthUnit::In | LengthUnit::Ft => (si / 0.0254f64.powi(2) * 0.3048, "in²/ft"),
        LengthUnit::Cm => (si * 1.0e4, "cm²/m"),
        _ => (si * 1.0e6, "mm²/m"),
    }
}

/// Short display of a reinforcement area (no unit).
pub fn fmt_rebar(units: &UnitSystem, si: f64) -> String {
    let (v, _) = rebar_area(units, si);
    if v >= 100.0 {
        format!("{v:.0}")
    } else if v >= 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    }
}

/// Text of a member label: the ratio, or the required top / bottom steel of a concrete beam.
pub fn label_text(units: &UnitSystem, row: &MemberRow) -> Option<String> {
    if !row.is_checked() {
        return match row.status {
            CheckStatus::NotSupported(_) => Some("n/s".into()),
            _ => None,
        };
    }
    match row.kind {
        // Beams in design mode show the required steel; in check mode the ratio.
        RowKind::ConcreteBeam if row.ratio.is_none() => Some(format!("T {}  B {}", fmt_rebar(units, row.as_top?), fmt_rebar(units, row.as_bottom?))),
        _ => row.ratio.map(|r| format!("{r:.2}")),
    }
}

/// Colours the overlay uses (from the model window palette).
pub struct OverlayColors {
    pub text: Color32,
    pub background: Color32,
    pub frame: Color32,
}

/// Ratio labels and the legend, drawn over the model window.
pub fn draw_overlay(painter: &egui::Painter, state: &State, frames: &[(FrameId, Pos2, Pos2)], rect: Rect, colors: &OverlayColors) {
    if !display_active(state) {
        return;
    }
    let units = state.units();
    let mut placed: Vec<Rect> = Vec::new();
    let legend = draw_legend(painter, state, crate::viewport::view_cube::panel_rect(state, rect), colors);
    if let Some(l) = legend {
        placed.push(l);
    }
    if super::service::deflection_shown(state) {
        if state.design_ui.display.labels {
            deflection_labels(painter, state, frames, rect, colors, &mut placed);
        }
        return;
    }
    if state.design_ui.display.labels {
        let font = FontId::proportional(10.5);
        let shown: Vec<(&MemberRow, Pos2, Pos2)> = frames
            .iter()
            .filter_map(|(id, a, b)| {
                let row = DesignKind::ALL.into_iter().filter(|k| state.design_ui.shown(*k)).find_map(|k| valid_run(state, k)?.row(*id))?;
                Some((row, *a, *b))
            })
            .collect();
        let mut galleys = Vec::new();
        let mut candidates = Vec::new();
        for (row, a, b) in &shown {
            let Some(text) = label_text(&units, row) else { continue };
            let galley = painter.layout_no_wrap(text, font.clone(), colors.text);
            candidates.push(LabelCandidate { ratio: row.color_ratio.unwrap_or(-1.0), a: *a, b: *b, size: galley.size() });
            galleys.push((*row, galley));
        }
        let three_d = state.view == crate::state::ViewPlane::ThreeD;
        for (k, r) in place_labels(&candidates, rect, &placed, three_d) {
            let (row, galley) = &galleys[k];
            let [cr, cg, cb] = row_colour(state, row);
            painter.rect_filled(r, 2.0, colors.background.gamma_multiply(0.78));
            painter.rect_stroke(r, 2.0, Stroke::new(1.0, Color32::from_rgb(cr, cg, cb)), StrokeKind::Inside);
            painter.galley(r.min + vec2(LABEL_PAD, LABEL_PAD), galley.clone(), colors.text);
        }
    }
}

/// Padding between a label's text and its frame.
const LABEL_PAD: f32 = 2.0;
/// Extra clearance between labels in 3D views, where members cross at all angles.
const GAP_3D: f32 = 4.0;

/// A member label to place: the member's projected end points and the text size.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LabelCandidate {
    pub ratio: f64,
    pub a: Pos2,
    pub b: Pos2,
    pub size: egui::Vec2,
}

/// Chooses which labels to draw and where (index into `candidates`, framed
/// rectangle). Labels are placed highest ratio first, so overstressed members
/// win; a label whose rectangle would overlap one already placed (or an
/// obstacle such as the legend), or leave the view, is skipped. Vertical
/// members get the label beside the line, others above it. In 3D views the
/// labels also keep a small gap from each other, and members seen nearly
/// end-on (projected shorter than 0.8 of the label width) get none, since their label
/// cannot be told apart from their neighbours'.
pub(crate) fn place_labels(candidates: &[LabelCandidate], view: Rect, obstacles: &[Rect], three_d: bool) -> Vec<(usize, Rect)> {
    let mut order: Vec<usize> = (0..candidates.len()).collect();
    // Ratios are compared at display precision so round-off differences between
    // equation solvers never reorder members whose ratios read the same.
    order.sort_by(|&i, &j| label_key(candidates[j].ratio).cmp(&label_key(candidates[i].ratio)).then(i.cmp(&j)));
    let mut taken: Vec<Rect> = obstacles.to_vec();
    let mut out = Vec::new();
    for k in order {
        let c = &candidates[k];
        let mid = c.a + (c.b - c.a) * 0.5;
        if !view.contains(mid) {
            continue;
        }
        let d = c.b - c.a;
        if three_d && d.length() < 0.8 * c.size.x {
            continue;
        }
        let at = if d.x.abs() < d.y.abs() * 0.35 { mid + vec2(5.0, -c.size.y / 2.0) } else { mid + vec2(-c.size.x / 2.0, -c.size.y - 4.0) };
        let r = Rect::from_min_size(at, c.size).expand(LABEL_PAD);
        let probe = if three_d { r.expand(GAP_3D) } else { r };
        if taken.iter().any(|p| p.intersects(probe)) || !view.contains_rect(r) {
            continue;
        }
        taken.push(r);
        out.push((k, r));
    }
    out
}

/// Deflection ratio labels of the checked members.
fn deflection_labels(painter: &egui::Painter, state: &State, frames: &[(FrameId, Pos2, Pos2)], rect: Rect, colors: &OverlayColors, placed: &mut Vec<Rect>) {
    let Some(checks) = super::service::deflections(state) else { return };
    let by_frame: HashMap<FrameId, &MemberDeflection> = checks.iter().map(|c| (c.frame, c)).collect();
    let shown: Vec<(&MemberDeflection, Pos2, Pos2)> = frames.iter().filter_map(|(id, a, b)| Some((*by_frame.get(id)?, *a, *b))).filter(|(c, _, _)| c.source.is_some()).collect();
    let galleys: Vec<_> = shown.iter().map(|(c, _, _)| painter.layout_no_wrap(format!("{:.2}", c.ratio), FontId::proportional(10.5), colors.text)).collect();
    let candidates: Vec<LabelCandidate> = shown.iter().zip(&galleys).map(|((c, a, b), g)| LabelCandidate { ratio: c.ratio, a: *a, b: *b, size: g.size() }).collect();
    let three_d = state.view == crate::state::ViewPlane::ThreeD;
    for (k, r) in place_labels(&candidates, rect, placed, three_d) {
        placed.push(r);
        painter.rect_filled(r, 2.0, colors.background.gamma_multiply(0.78));
        painter.rect_stroke(r, 2.0, Stroke::new(1.0, rgb(deflection_rgb(state.colours.ratio, shown[k].0))), StrokeKind::Inside);
        painter.galley(r.min + vec2(LABEL_PAD, LABEL_PAD), galleys[k].clone(), colors.text);
    }
}

/// One line of the legend.
enum Swatch {
    Solid([u8; 3]),
    /// Gradient over a ratio range.
    Ramp(f64, f64),
}

fn swatch(painter: &egui::Painter, r: Rect, s: &Swatch, scheme: RatioScheme) {
    match s {
        Swatch::Solid(c) => {
            painter.rect_filled(r, 1.0, rgb(*c));
        }
        Swatch::Ramp(lo, hi) => {
            let mut mesh = Mesh::default();
            let steps = 12;
            for k in 0..=steps {
                let f = k as f64 / steps as f64;
                let x = r.left() + r.width() * f as f32;
                let c = rgb(ratio_rgb_in(scheme, lo + (hi - lo) * f));
                mesh.colored_vertex(pos2(x, r.top()), c);
                mesh.colored_vertex(pos2(x, r.bottom()), c);
                if k > 0 {
                    let i = 2 * k as u32;
                    mesh.add_triangle(i - 2, i - 1, i + 1);
                    mesh.add_triangle(i - 2, i + 1, i);
                }
            }
            painter.add(Shape::mesh(mesh));
        }
    }
}

fn drift_criterion_text(check: &DriftCheck) -> String {
    use keystone_design::common::serviceability::DriftCriterion;
    match check.criterion {
        DriftCriterion::Wind { limit_divisor } => format!("Wind: drift / H <= 1/{limit_divisor}"),
        DriftCriterion::Seismic { allowable_ratio, .. } => format!("Seismic: Cd drift / Ie / H <= {allowable_ratio}"),
    }
}

/// The legend panel at the top right of the window; returns its rectangle.
pub fn draw_legend(painter: &egui::Painter, state: &State, rect: Rect, colors: &OverlayColors) -> Option<Rect> {
    let runs: Vec<_> = DesignKind::ALL.into_iter().filter(|k| state.design_ui.shown(*k)).filter_map(|k| valid_run(state, k)).collect();
    let deflection = super::service::deflections(state).filter(|_| super::service::deflection_shown(state));
    let drift = super::service::drift_check(state).filter(|_| super::service::drift_shown(state));
    if runs.is_empty() && deflection.is_none() && drift.is_none() {
        return None;
    }
    let scheme = state.colours.ratio;
    let fail = ratio_rgb_in(scheme, f64::INFINITY);
    let bands = |lines: &mut Vec<(Option<Swatch>, String, bool)>, over: &str| {
        lines.push((Some(Swatch::Solid(fail)), format!("> 1.00  {over}"), false));
        for &(lo, hi, label) in crate::colours::ratio_bands(scheme) {
            lines.push((Some(Swatch::Ramp(lo, hi)), label.into(), false));
        }
    };
    let mut lines: Vec<(Option<Swatch>, String, bool)> = Vec::new();
    if let Some(check) = drift {
        lines.push((None, "Storey drift / limit".into(), true));
        lines.push((None, drift_criterion_text(check), false));
        bands(&mut lines, "over the limit");
        lines.push((Some(Swatch::Solid(NOT_DESIGNED)), "Not a column / no storey".into(), false));
        let over = check.storeys.iter().filter(|s| s.ratio > 1.0).count();
        lines.push((None, format!("{} storey result(s), {over} over", check.storeys.len()), false));
        return Some(legend_panel(painter, rect, colors, lines, scheme));
    }
    if let Some(checks) = deflection {
        let p = &state.design_ui.service.deflection.params;
        lines.push((None, "Deflection / limit".into(), true));
        lines.push((None, format!("Live L/{}, total L/{}", p.live_divisor, p.total_divisor), false));
        bands(&mut lines, "over the limit");
        lines.push((Some(Swatch::Solid(NOT_DESIGNED)), "Not checked".into(), false));
        let over = checks.iter().filter(|c| c.status == CheckStatus::Overstressed).count();
        lines.push((None, format!("{} checked, {over} over", checks.iter().filter(|c| c.source.is_some()).count()), false));
        return Some(legend_panel(painter, rect, colors, lines, scheme));
    }
    for run in &runs {
        let what = match run.kind {
            DesignKind::Steel => "Steel",
            DesignKind::Concrete => "Concrete",
        };
        lines.push((None, format!("{what}: {}", run.code), true));
    }
    if state.design_ui.display.by_status {
        // Status view: one colour per status, with the member counts.
        lines.push((None, "Design status".into(), false));
        let mut counts = [0usize; 5];
        for row in runs.iter().flat_map(|r| &r.rows) {
            counts[DesignStatus::ALL.iter().position(|s| *s == row_status(row)).unwrap_or(4)] += 1;
        }
        for (k, s) in DesignStatus::ALL.into_iter().enumerate() {
            if counts[k] > 0 || matches!(s, DesignStatus::Fail | DesignStatus::Pass | DesignStatus::NotDesigned) {
                lines.push((Some(Swatch::Solid(status_rgb(scheme, s))), format!("{}  ({})", s.label(), counts[k]), false));
            }
        }
        return Some(legend_panel(painter, rect, colors, lines, scheme));
    }
    lines.push((None, "Demand / capacity".into(), false));
    bands(&mut lines, "overstressed");
    let any = |f: &dyn Fn(&MemberRow) -> bool| runs.iter().any(|r| r.rows.iter().any(f));
    if any(&|r| matches!(r.status, CheckStatus::NotSupported(_))) {
        lines.push((Some(Swatch::Solid(NOT_SUPPORTED)), "Not supported".into(), false));
    }
    lines.push((Some(Swatch::Solid(NOT_DESIGNED)), "Not designed".into(), false));
    if any(&|r| r.kind == RowKind::ConcreteBeam && r.is_checked() && r.ratio.is_none()) {
        let (_, unit) = rebar_area(&state.units(), 0.0);
        lines.push((None, "Designed beams: As,req / As,max".into(), false));
        if state.design_ui.display.labels {
            lines.push((None, format!("Labels: top / bottom As ({unit})"), false));
        }
    }
    for run in &runs {
        let (pass, over, other) = run.counts();
        let what = match run.kind {
            DesignKind::Steel => "Steel",
            DesignKind::Concrete => "Concrete",
        };
        let mut text = format!("{what}: {pass} OK, {over} over");
        if other > 0 {
            text.push_str(&format!(", {other} n/d"));
        }
        lines.push((None, text, false));
    }
    Some(legend_panel(painter, rect, colors, lines, scheme))
}

fn legend_panel(painter: &egui::Painter, rect: Rect, colors: &OverlayColors, lines: Vec<(Option<Swatch>, String, bool)>, scheme: RatioScheme) -> Rect {
    let font = FontId::proportional(11.0);
    let bold = FontId::proportional(12.0);
    let galleys: Vec<_> = lines
        .iter()
        .map(|(s, text, title)| (s, painter.layout_no_wrap(text.clone(), if *title { bold.clone() } else { font.clone() }, colors.text)))
        .collect();
    let sw = 22.0;
    let width = galleys.iter().map(|(s, g)| g.size().x + if s.is_some() { sw + 6.0 } else { 0.0 }).fold(0.0, f32::max) + 20.0;
    let line_h = 16.0;
    let height = galleys.len() as f32 * line_h + 14.0;
    let panel = Rect::from_min_size(pos2(rect.right() - 12.0 - width, rect.top() + 34.0), vec2(width, height));
    painter.rect(panel, 4.0, colors.background.gamma_multiply(0.92), Stroke::new(1.0, colors.frame), StrokeKind::Inside);
    let mut y = panel.top() + 8.0;
    for (s, galley) in galleys {
        let mut x = panel.left() + 10.0;
        if let Some(s) = s {
            let r = Rect::from_min_size(pos2(x, y + 3.0), vec2(sw, 10.0));
            swatch(painter, r, s, scheme);
            x += sw + 6.0;
        }
        painter.galley(pos2(x, y), galley, colors.text);
        y += line_h;
    }
    panel
}

/// Caption of the model window while design ratios are shown.
pub fn caption(state: &State) -> Option<String> {
    if !display_active(state) {
        return None;
    }
    if super::service::deflection_shown(state) {
        return Some("Deflection ratios".into());
    }
    if super::service::drift_shown(state) {
        return Some("Storey drift ratios".into());
    }
    let parts: Vec<String> = DesignKind::ALL
        .into_iter()
        .filter(|k| state.design_ui.shown(*k))
        .filter_map(|k| valid_run(state, k))
        .map(|r| match r.kind {
            DesignKind::Steel => format!("Steel design ratios ({})", r.code),
            DesignKind::Concrete => format!("Concrete design ({})", r.code),
        })
        .collect();
    Some(parts.join(" + "))
}

/// Tooltip line for a frame while design results exist.
pub fn tooltip_line(state: &State, id: FrameId) -> Option<String> {
    let (_, row) = super::row_of(state, id)?;
    let units = state.units();
    Some(match (&row.status, row.kind) {
        (CheckStatus::NotSupported(r), _) => format!("Design: not supported ({r})"),
        (CheckStatus::NoResults, _) => "Design: no results".into(),
        (_, RowKind::ConcreteBeam) if row.ratio.is_none() => {
            let (_, unit) = rebar_area(&units, 0.0);
            format!(
                "Design: As top {} / bottom {} {unit}{}",
                fmt_rebar(&units, row.as_top.unwrap_or(0.0)),
                fmt_rebar(&units, row.as_bottom.unwrap_or(0.0)),
                if row.status == CheckStatus::Overstressed { " (overstressed)" } else { "" }
            )
        }
        (status, _) => format!("Design: D/C {:.3} {} ({})", row.ratio.unwrap_or(0.0), status.label(), row.governing),
    })
}

/// Sort key for ratio labels: the ratio at display precision (1e-4).
fn label_key(ratio: f64) -> i64 {
    if ratio.is_finite() { (ratio * 1e4).round() as i64 } else { i64::MAX }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramp_bands() {
        assert_eq!(ratio_rgb(0.0), [45, 95, 220]);
        assert!(ratio_rgb(0.7)[1] > 150, "green-yellow");
        let o = ratio_rgb(0.95);
        assert!(o[0] > 230 && o[1] > 100 && o[1] < 170 && o[2] < 60, "orange {o:?}");
        assert_eq!(ratio_rgb(1.0001), RED);
        assert_eq!(ratio_rgb(f64::NAN), RED);
        // Cool below 0.5: blue dominates red.
        let c = ratio_rgb(0.3);
        assert!(c[2] > c[0]);
    }

    #[test]
    fn labels_never_overlap_and_high_ratios_win() {
        let view = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        let size = vec2(30.0, 12.0);
        // A dense 3D-like tangle: 200 members crossing around the centre.
        let mut cands = Vec::new();
        for i in 0..200 {
            let t = i as f32 * 0.37;
            let c = pos2(400.0 + 60.0 * t.sin(), 300.0 + 40.0 * (1.3 * t).cos());
            let d = vec2(80.0 * (0.7 * t).cos(), 50.0 * (0.9 * t).sin());
            cands.push(LabelCandidate { ratio: (i % 17) as f64 / 10.0, a: c - d, b: c + d, size });
        }
        for three_d in [false, true] {
            let placed = place_labels(&cands, view, &[], three_d);
            assert!(!placed.is_empty() && placed.len() < cands.len());
            for (i, (_, a)) in placed.iter().enumerate() {
                for (_, b) in &placed[i + 1..] {
                    assert!(!a.intersects(*b), "{a:?} overlaps {b:?}");
                }
            }
            // The highest ratio is always shown.
            let best = (0..cands.len()).max_by(|&i, &j| label_key(cands[i].ratio).cmp(&label_key(cands[j].ratio)).then(j.cmp(&i))).unwrap();
            assert_eq!(placed[0].0, best);
        }
        // An obstacle (the legend) keeps labels away.
        let legend = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
        assert!(place_labels(&cands, view, &[legend], false).is_empty());
        // Plan/elevation: well separated labels are all kept, with or without the 3D gap.
        let grid: Vec<LabelCandidate> = (0..5).map(|i| LabelCandidate { ratio: 0.5, a: pos2(50.0 + 150.0 * i as f32, 300.0), b: pos2(150.0 + 150.0 * i as f32, 300.0), size }).collect();
        assert_eq!(place_labels(&grid, view, &[], false).len(), 5);
        assert_eq!(place_labels(&grid, view, &[], true).len(), 5);
        // 3D: a member seen end-on gets no label; in plan it would.
        let end_on = [LabelCandidate { ratio: 0.9, a: pos2(400.0, 300.0), b: pos2(402.0, 301.0), size }];
        assert!(place_labels(&end_on, view, &[], true).is_empty());
        assert_eq!(place_labels(&end_on, view, &[], false).len(), 1);
    }

    #[test]
    fn rebar_units() {
        assert_eq!(rebar_area(&UnitSystem::KN_M_C, 1.0e-3), (1000.0, "mm²"));
        let (v, u) = rebar_area(&UnitSystem::KIP_IN_F, 0.0254 * 0.0254);
        assert!((v - 1.0).abs() < 1e-12 && u == "in²");
        assert_eq!(fmt_rebar(&UnitSystem::KN_M_C, 1.2346e-3), "1235");
    }
}
