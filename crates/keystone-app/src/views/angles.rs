//! View › Set view angles…: the camera direction of the active model window
//! typed in as a plan angle and an elevation, with presets for the sides and
//! the three-quarter views, and the projection (parallel or perspective).
//!
//! The window edits a copy (section 2.9 of `docs/architecture.md`): OK
//! applies and closes, Apply applies, Cancel closes. While nothing is typed
//! in, the fields follow the view, so orbiting the model or switching the
//! active window shows its current angles. The camera keeps global Z up, so
//! there is no roll angle.

use crate::state::{State, ViewPlane};
use crate::viewport::view_cube::{CubeRegion, HOME};
use crate::widgets::Footer;
use eframe::egui::{self, Color32, Context, Pos2, RichText, Sense, Stroke, Ui, pos2, vec2};

/// Camera direction and projection, in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Angles {
    /// Plan angle of the eye around global Z, from +X towards +Y.
    pub azimuth: f64,
    /// Height angle of the eye above the XY plane (90° looks straight down).
    pub elevation: f64,
    pub perspective: bool,
    /// Vertical field of view of the perspective projection.
    pub fov: f64,
}

impl Angles {
    /// The angles of the active window's camera.
    pub fn of(state: &State) -> Self {
        let c = &state.camera;
        Self { azimuth: normalise(c.yaw.to_degrees()), elevation: c.pitch.to_degrees(), perspective: c.perspective, fov: c.fov_y.to_degrees() }
    }

    /// Puts the angles into the active window. A plan or elevation window
    /// becomes a 3D window (their direction is fixed by the view plane).
    pub fn apply(&self, state: &mut State) {
        if state.view != ViewPlane::ThreeD {
            state.view = ViewPlane::ThreeD;
            state.fit_requested = true;
        }
        let c = &mut state.camera;
        c.set_view(self.azimuth, self.elevation.clamp(-90.0, 90.0));
        c.perspective = self.perspective;
        c.fov_y = self.fov.clamp(5.0, 120.0).to_radians();
        state.status = format!("View: plan angle {:.1}°, elevation {:.1}°", self.azimuth, self.elevation);
    }
}

/// Angle in degrees in −180° < a ≤ 180°.
pub fn normalise(a: f64) -> f64 {
    let r = (a + 180.0).rem_euclid(360.0) - 180.0;
    if r <= -180.0 + 1e-9 { 180.0 } else { r }
}

/// Presets: name and (azimuth, elevation).
pub fn presets() -> Vec<(&'static str, (f64, f64))> {
    let iso = HOME.1;
    vec![
        ("Front right", (HOME.0, iso)),
        ("Front left", (-120.0, iso)),
        ("Back right", (60.0, iso)),
        ("Back left", (120.0, iso)),
        ("Top", CubeRegion::TOP.camera_angles()),
        ("Front", CubeRegion::FRONT.camera_angles()),
        ("Right", CubeRegion::RIGHT.camera_angles()),
        ("Back", CubeRegion::BACK.camera_angles()),
        ("Left", CubeRegion::LEFT.camera_angles()),
        ("Bottom", CubeRegion::BOTTOM.camera_angles()),
    ]
}

/// The Set view angles window.
#[derive(Debug, Default)]
pub struct ViewAnglesWindow {
    pub open: bool,
    /// The angles as typed, and the angles they started from.
    draft: Option<(Angles, Angles)>,
}

impl ViewAnglesWindow {
    pub fn open(&mut self, state: &State) {
        self.open = true;
        let now = Angles::of(state);
        self.draft = Some((now, now));
    }

    /// The angles typed in (for tests).
    pub fn draft(&self) -> Option<Angles> {
        self.draft.map(|d| d.0)
    }

    pub fn draft_mut(&mut self) -> Option<&mut Angles> {
        self.draft.as_mut().map(|d| &mut d.0)
    }

    pub fn show(&mut self, ctx: &Context, state: &mut State, window: &str) {
        if !self.open {
            return;
        }
        let now = Angles::of(state);
        let (draft, base) = self.draft.get_or_insert((now, now));
        // Nothing typed in: follow the view.
        if draft == base && *base != now {
            *draft = now;
            *base = now;
        }
        let mut open = true;
        let mut footer = None;
        crate::util::dialog(ctx, "Set view angles").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            crate::widgets::window_body(ui, |ui| body(ui, draft, state, window));
            footer = crate::widgets::edit_footer(ui, draft != base, None);
        });
        match footer {
            Some(Footer::Ok) | Some(Footer::Apply) => {
                draft.apply(state);
                *base = Angles::of(state);
                *draft = *base;
                if footer == Some(Footer::Ok) {
                    open = false;
                }
            }
            Some(Footer::Cancel) => open = false,
            None => {}
        }
        if !open {
            self.open = false;
            self.draft = None;
        }
    }
}

fn body(ui: &mut Ui, a: &mut Angles, state: &State, window: &str) {
    let t = crate::theme::tokens();
    ui.label(RichText::new(format!("The direction the active model window looks from: {window}.")).weak());
    if state.view != ViewPlane::ThreeD {
        ui.label(RichText::new("This window shows a plan or an elevation: applying turns it into a 3D view.").color(ui.visuals().warn_fg_color));
    }
    ui.add_space(t.space_md);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            crate::theme::section_heading(ui, "Angles");
            egui::Grid::new("view_angles_grid").num_columns(2).spacing(t.grid_spacing).show(ui, |ui| {
                ui.label("Plan angle");
                ui.add(egui::DragValue::new(&mut a.azimuth).speed(0.5).range(-360.0..=360.0).suffix(" °").max_decimals(1))
                    .on_hover_text("Angle of the eye around the vertical axis, from +X towards +Y (−90° looks from the front, 0° from the right)");
                ui.end_row();
                ui.label("Elevation");
                ui.add(egui::DragValue::new(&mut a.elevation).speed(0.5).range(-90.0..=90.0).suffix(" °").max_decimals(1))
                    .on_hover_text("Height angle of the eye above the horizontal plane: 0° level, 90° straight down, −90° from below");
                ui.end_row();
            });
            ui.label(RichText::new("The view keeps global Z up (no roll).").small().weak());
            ui.add_space(t.space_md);
            crate::theme::section_heading(ui, "Projection");
            ui.horizontal(|ui| {
                ui.radio_value(&mut a.perspective, false, "Parallel");
                ui.radio_value(&mut a.perspective, true, "Perspective");
            });
            ui.add_enabled_ui(a.perspective, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Field of view");
                    ui.add(egui::DragValue::new(&mut a.fov).speed(0.5).range(5.0..=120.0).suffix(" °").max_decimals(1));
                });
            });
        });
        ui.add_space(t.space_lg);
        sketch(ui, a);
    });
    ui.add_space(t.space_md);
    crate::theme::section_heading(ui, "Presets");
    let all = presets();
    for (row, items) in [("Three-quarter", &all[..4]), ("Sides", &all[4..])] {
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(vec2(86.0, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| ui.label(RichText::new(row).weak()));
            for (name, (az, el)) in items {
                let on = (normalise(a.azimuth) - normalise(*az)).abs() < 0.05 && (a.elevation - el).abs() < 0.05;
                if ui.selectable_label(on, *name).clicked() {
                    a.azimuth = normalise(*az);
                    a.elevation = *el;
                }
            }
        });
    }
}

/// Plan (azimuth) and side (elevation) sketch of the eye around the model.
fn sketch(ui: &mut Ui, a: &Angles) {
    let size = vec2(150.0, 236.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect);
    let v = ui.visuals();
    let line = Stroke::new(1.0, v.weak_text_color());
    let accent = crate::theme::colors(ui).accent;
    let text = v.text_color();
    let font = egui::FontId::proportional(10.5);
    let eye = |p: &egui::Painter, at: Pos2| {
        p.circle_filled(at, 4.0, accent);
    };
    // Plan: X right, Y up; the model as a square, the eye on a circle.
    let c = pos2(rect.center().x, rect.top() + 62.0);
    let r = 42.0;
    p.circle_stroke(c, r, line);
    p.rect_stroke(egui::Rect::from_center_size(c, vec2(18.0, 18.0)), 1.0, Stroke::new(1.2, text), egui::StrokeKind::Middle);
    p.arrow(c, vec2(r + 10.0, 0.0), Stroke::new(1.0, Color32::from_rgb(210, 70, 70)));
    p.text(c + vec2(r + 12.0, 0.0), egui::Align2::LEFT_CENTER, "X", font.clone(), Color32::from_rgb(210, 70, 70));
    p.arrow(c, vec2(0.0, -(r + 10.0)), Stroke::new(1.0, Color32::from_rgb(60, 160, 90)));
    p.text(c + vec2(0.0, -(r + 12.0)), egui::Align2::CENTER_BOTTOM, "Y", font.clone(), Color32::from_rgb(60, 160, 90));
    let az = a.azimuth.to_radians() as f32;
    let at = c + vec2(az.cos(), -az.sin()) * r;
    p.line_segment([at, c], Stroke::new(1.2, accent));
    eye(&p, at);
    p.text(pos2(c.x, c.y + r + 12.0), egui::Align2::CENTER_TOP, format!("Plan {:.1}°", a.azimuth), font.clone(), text);
    // Side: the eye on a quarter circle above (or below) the horizontal.
    let c = pos2(rect.left() + 34.0, rect.bottom() - 32.0);
    let r = 48.0;
    p.line_segment([c + vec2(-6.0, 0.0), c + vec2(r + 30.0, 0.0)], line);
    p.line_segment([c, c + vec2(0.0, -(r + 6.0))], line);
    p.rect_stroke(egui::Rect::from_min_size(c + vec2(-6.0, -12.0), vec2(12.0, 12.0)), 1.0, Stroke::new(1.2, text), egui::StrokeKind::Middle);
    let el = a.elevation.to_radians() as f32;
    let at = c + vec2(el.cos(), -el.sin()) * r;
    let arc: Vec<Pos2> = (0..=16).map(|k| el * k as f32 / 16.0).map(|t| c + vec2(t.cos(), -t.sin()) * (r * 0.55)).collect();
    p.add(egui::Shape::line(arc, line));
    p.line_segment([at, c], Stroke::new(1.2, accent));
    eye(&p, at);
    p.text(pos2(rect.left(), rect.bottom() - 16.0), egui::Align2::LEFT_TOP, format!("Elevation {:.1}°", a.elevation), font, text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use keystone_core::templates;

    #[test]
    fn angles_round_trip_through_the_camera() {
        let mut s = State::new(templates::portal_frame_2d(2, 6.0, 2, 3.5));
        let a = Angles { azimuth: 30.0, elevation: 45.0, perspective: true, fov: 50.0 };
        a.apply(&mut s);
        let b = Angles::of(&s);
        assert!((b.azimuth - 30.0).abs() < 1e-9 && (b.elevation - 45.0).abs() < 1e-9);
        assert!(b.perspective && (b.fov - 50.0).abs() < 1e-9);
        // A plan window becomes a 3D window.
        s.view = ViewPlane::Plan(0);
        Angles { azimuth: -90.0, elevation: 90.0, perspective: false, fov: 35.0 }.apply(&mut s);
        assert_eq!(s.view, ViewPlane::ThreeD);
        assert!((s.camera.basis().toward_eye - glam::DVec3::Z).length() < 1e-9);
    }

    #[test]
    fn presets_and_normalised_angles() {
        assert_eq!(normalise(300.0), -60.0);
        assert_eq!(normalise(-180.0), 180.0);
        assert_eq!(normalise(540.0), 180.0);
        let p = presets();
        assert_eq!(p.len(), 10);
        assert!(p.iter().any(|(n, a)| *n == "Front" && *a == (-90.0, 0.0)));
        assert!(p.iter().any(|(n, a)| *n == "Top" && *a == (-90.0, 90.0)));
    }
}
