//! The view cube in the top-right corner of 3D model windows.
//!
//! A cube that turns with the camera. Its six faces, twelve edges and eight
//! corners can be clicked to look at the model from that side (faces), from
//! between two sides (edges) or from a corner (three-quarter views); a drag
//! on the cube orbits the view. Next to it: a home button (the default
//! three-quarter view, zoomed to fit) and two buttons that turn the view by
//! 90° about the vertical axis.
//!
//! Sides are named in the project's axis convention (global Z up): Top +Z,
//! Bottom −Z, Front −Y (the side the XZ elevation is seen from), Back +Y,
//! Right +X (the side the YZ elevation is seen from), Left −X.
//!
//! Plan and elevation windows do not show the cube: their direction is fixed
//! by the view plane, and the axes triad (bottom left) already says which
//! way the axes point. While flying through the model the cube is hidden too.

use super::camera::{Basis, Camera};
use super::*;
use glam::DVec3;

/// Side of the square the cube and its buttons take in the top-right corner.
pub(crate) const BOX: f32 = 100.0;
/// Margin between the box and the window edges.
const MARGIN: f32 = 6.0;
/// Half the side of the cube on screen, in pixels.
const HALF: f32 = 25.0;
/// Width of the edge band of each face, as a part of the face's side (the
/// rest of the face, in the middle, belongs to the face itself).
const BAND: f64 = 0.22;
/// The default three-quarter view (the home button): from the front right.
pub const HOME: (f64, f64) = (-60.0, 28.0);

/// A face, edge or corner of the cube: the signs (−1, 0, +1) of the global
/// axes it lies on. A face has one non-zero sign, an edge two, a corner three.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CubeRegion(pub [i8; 3]);

impl CubeRegion {
    pub const TOP: Self = Self([0, 0, 1]);
    pub const BOTTOM: Self = Self([0, 0, -1]);
    pub const FRONT: Self = Self([0, -1, 0]);
    pub const BACK: Self = Self([0, 1, 0]);
    pub const RIGHT: Self = Self([1, 0, 0]);
    pub const LEFT: Self = Self([-1, 0, 0]);

    /// Unit vector from the model towards the eye for this region.
    pub fn direction(self) -> DVec3 {
        DVec3::new(self.0[0] as f64, self.0[1] as f64, self.0[2] as f64).normalize_or_zero()
    }

    /// Camera (yaw, pitch) in degrees that looks at the model from this region.
    pub fn camera_angles(self) -> (f64, f64) {
        angles_for(self.direction())
    }

    /// "Top", "Front right edge", "Top front right corner", ….
    pub fn name(self) -> String {
        let [x, y, z] = self.0;
        let words: Vec<&str> = [
            match z {
                1 => Some("top"),
                -1 => Some("bottom"),
                _ => None,
            },
            match y {
                -1 => Some("front"),
                1 => Some("back"),
                _ => None,
            },
            match x {
                1 => Some("right"),
                -1 => Some("left"),
                _ => None,
            },
        ]
        .into_iter()
        .flatten()
        .collect();
        let kind = match words.len() {
            1 => "",
            2 => " edge",
            _ => " corner",
        };
        let mut text = format!("{}{kind}", words.join(" "));
        if let Some(first) = text.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        text
    }

    /// Label written on a face.
    fn face_label(self) -> &'static str {
        match self.0 {
            [0, 0, 1] => "Top",
            [0, 0, -1] => "Bottom",
            [0, -1, 0] => "Front",
            [0, 1, 0] => "Back",
            [1, 0, 0] => "Right",
            _ => "Left",
        }
    }

    /// The global direction the camera looks along, for the hover text.
    fn looking_along(self) -> String {
        let d = -self.direction();
        let names = ["X", "Y", "Z"];
        let parts: Vec<String> = (0..3).filter(|&k| d[k].abs() > 1e-9).map(|k| format!("{}{}", if d[k] > 0.0 { "+" } else { "−" }, names[k])).collect();
        parts.join(" ")
    }
}

/// Camera (yaw, pitch) in degrees for a view from direction `toward_eye`
/// (model → eye). Straight down or up the yaw is −90°, so X points right and
/// Y up on screen, as in a plan.
pub fn angles_for(toward_eye: DVec3) -> (f64, f64) {
    let d = toward_eye.normalize_or_zero();
    let pitch = d.z.clamp(-1.0, 1.0).asin().to_degrees();
    let yaw = if d.x.hypot(d.y) < 1e-9 { -90.0 } else { d.y.atan2(d.x).to_degrees() };
    (yaw, pitch)
}

/// Screen position of a point of the cube (cube coordinates −1..1).
fn to_screen(b: &Basis, center: Pos2, half: f32, p: DVec3) -> Pos2 {
    center + vec2(p.dot(b.right) as f32, -(p.dot(b.up) as f32)) * half
}

/// The cube region under a screen point: the cube drawn around `center`
/// with half side `half` pixels, seen along the camera `basis`.
pub fn hit(b: &Basis, center: Pos2, half: f32, pos: Pos2) -> Option<CubeRegion> {
    let (px, py) = (((pos.x - center.x) / half) as f64, (-(pos.y - center.y) / half) as f64);
    let origin = b.right * px + b.up * py + b.toward_eye * 4.0;
    let dir = -b.toward_eye;
    // Slab test against the cube [−1, 1]³: the entry face is the last slab entered.
    let (mut t_in, mut t_out, mut axis) = (f64::NEG_INFINITY, f64::INFINITY, None);
    for k in 0..3 {
        if dir[k].abs() < 1e-12 {
            if origin[k].abs() > 1.0 {
                return None;
            }
            continue;
        }
        let (t1, t2) = ((-1.0 - origin[k]) / dir[k], (1.0 - origin[k]) / dir[k]);
        let (lo, hi) = (t1.min(t2), t1.max(t2));
        if lo > t_in {
            t_in = lo;
            axis = Some(k);
        }
        t_out = t_out.min(hi);
    }
    let axis = axis?;
    if t_in > t_out {
        return None;
    }
    let p = origin + dir * t_in;
    let inner = 1.0 - 2.0 * BAND;
    let mut signs = [0i8; 3];
    for (k, s) in signs.iter_mut().enumerate() {
        *s = if k == axis {
            if p[k] > 0.0 { 1 } else { -1 }
        } else if p[k] > inner {
            1
        } else if p[k] < -inner {
            -1
        } else {
            0
        };
    }
    Some(CubeRegion(signs))
}

/// The buttons around the cube.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Button {
    Home,
    TurnLeft,
    TurnRight,
}

/// What the pointer is over in the cube's box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Region(CubeRegion),
    Button(Button),
}

/// A turn of the camera to new angles, drawn over a few frames.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Turn {
    from: (f64, f64),
    to: (f64, f64),
    start: f64,
    duration: f64,
}

/// Per-window state of the cube: the turn in progress.
#[derive(Debug, Default)]
pub(crate) struct CubeState {
    turn: Option<Turn>,
}

/// True when `state`'s window shows the cube in `rect`.
pub(crate) fn shown(state: &State, rect: Rect) -> bool {
    state.view_cube && state.view == ViewPlane::ThreeD && !state.flying && rect.width() >= 3.0 * BOX && rect.height() >= 2.0 * BOX
}

/// The part of the window for panels at the top right (legends, extremes):
/// left of the cube when the cube is shown.
pub(crate) fn panel_rect(state: &State, rect: Rect) -> Rect {
    if shown(state, rect) {
        Rect::from_min_max(rect.min, pos2(rect.max.x - BOX - MARGIN, rect.max.y))
    } else {
        rect
    }
}

fn layout(rect: Rect) -> (Rect, Pos2, [(Button, Rect); 3]) {
    let area = Rect::from_min_size(pos2(rect.right() - MARGIN - BOX, rect.top() + MARGIN), vec2(BOX, BOX));
    let center = area.center() + vec2(0.0, -4.0);
    let s = 18.0;
    let buttons = [
        (Button::Home, Rect::from_min_size(area.left_top(), vec2(s, s))),
        (Button::TurnLeft, Rect::from_min_size(area.left_bottom() + vec2(0.0, -s), vec2(s, s))),
        (Button::TurnRight, Rect::from_min_size(area.right_bottom() + vec2(-s, -s), vec2(s, s))),
    ];
    (area, center, buttons)
}

/// Where `region` is drawn in the window `rect` for `camera` (a point inside
/// the region on the side that faces the eye most), e.g. to click it.
pub fn region_point(camera: &Camera, rect: Rect, region: CubeRegion) -> Pos2 {
    let b = camera.basis();
    let (_, center, _) = layout(rect);
    let s = region.0;
    let face = (0..3).filter(|&k| s[k] != 0).max_by(|&i, &j| (s[i] as f64 * b.toward_eye[i]).total_cmp(&(s[j] as f64 * b.toward_eye[j]))).unwrap_or(2);
    let mut p = DVec3::ZERO;
    for k in 0..3 {
        p[k] = if k == face { s[k] as f64 } else { s[k] as f64 * (1.0 - BAND) };
    }
    to_screen(&b, center, HALF, p)
}

/// Centre of the home button in the window `rect`.
pub fn home_point(rect: Rect) -> Pos2 {
    layout(rect).2[0].1.center()
}

fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Angle `a` (degrees) moved by the shortest way towards `b`, by `f` (0..1).
fn lerp_angle(a: f64, b: f64, f: f64) -> f64 {
    let d = (b - a + 540.0).rem_euclid(360.0) - 180.0;
    a + d * f
}

/// Starts turning `camera` to `to` (yaw, pitch in degrees); at once when
/// animations are off.
fn turn_to(cube: &mut CubeState, camera: &mut Camera, to: (f64, f64), ui: &Ui) {
    let from = (camera.yaw.to_degrees(), camera.pitch.to_degrees());
    let duration = (ui.style().animation_time as f64 * 3.0).min(0.6);
    if duration <= 0.0 {
        camera.set_view(to.0, to.1);
        cube.turn = None;
    } else {
        cube.turn = Some(Turn { from, to, start: ui.input(|i| i.time), duration });
        ui.ctx().request_repaint();
    }
}

/// Moves a turn in progress on by one frame.
fn advance(cube: &mut CubeState, camera: &mut Camera, ui: &Ui) {
    let Some(t) = cube.turn else { return };
    let f = smoothstep((ui.input(|i| i.time) - t.start) / t.duration);
    camera.set_view(lerp_angle(t.from.0, t.to.0, f), t.from.1 + (t.to.1 - t.from.1) * f);
    if f >= 1.0 {
        cube.turn = None;
    } else {
        ui.ctx().request_repaint();
    }
}

/// Draws the cube of a model window and handles its clicks and drags.
/// True when a pointer button went down on it (activates the window).
pub(crate) fn show(ui: &mut Ui, painter: &egui::Painter, state: &mut State, cube: &mut CubeState, key: u32, rect: Rect, pal: &Palette) -> bool {
    if !shown(state, rect) {
        cube.turn = None;
        return false;
    }
    advance(cube, &mut state.camera, ui);
    let (area, center, buttons) = layout(rect);
    let response = ui.interact(area, ui.scope_id().with(("view_cube", key)), Sense::click_and_drag());
    let basis = state.camera.basis();
    let target = response.hover_pos().and_then(|p| {
        buttons.iter().find(|(_, r)| r.contains(p)).map(|(b, _)| Target::Button(*b)).or_else(|| hit(&basis, center, HALF, p).map(Target::Region))
    });
    if response.dragged() {
        let d = response.drag_delta();
        cube.turn = None;
        state.camera.orbit(d.x, d.y);
    } else if response.clicked() {
        match target {
            Some(Target::Region(r)) => {
                turn_to(cube, &mut state.camera, r.camera_angles(), ui);
                state.status = format!("View from the {}", r.name().to_lowercase());
            }
            Some(Target::Button(Button::Home)) => {
                turn_to(cube, &mut state.camera, HOME, ui);
                state.fit_requested = true;
                state.status = "Default view".into();
            }
            Some(Target::Button(b)) => {
                let yaw = state.camera.yaw.to_degrees();
                // Turn to the next quarter (sides and corners stay sides and corners).
                let step = if b == Button::TurnLeft { -90.0 } else { 90.0 };
                let pitch = state.camera.pitch.to_degrees();
                turn_to(cube, &mut state.camera, (yaw + step, pitch), ui);
            }
            None => {}
        }
    }
    if target.is_some() || response.dragged() {
        ui.ctx().set_cursor_icon(if response.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::PointingHand });
    }
    draw(painter, &state.camera.basis(), center, &buttons, target, pal);
    let tip = match target {
        Some(Target::Region(r)) => Some(format!("{}: look along {}\nDrag the cube to rotate the view", r.name(), r.looking_along())),
        Some(Target::Button(Button::Home)) => Some("Default view (three-quarter view from the front right, zoomed to fit)".to_string()),
        Some(Target::Button(Button::TurnLeft)) => Some("Turn the view 90° to the left".to_string()),
        Some(Target::Button(Button::TurnRight)) => Some("Turn the view 90° to the right".to_string()),
        None => None,
    };
    let pressed = response.is_pointer_button_down_on() && ui.input(|i| i.pointer.any_pressed());
    if let Some(tip) = tip {
        if !response.dragged() {
            response.on_hover_text(tip);
        }
    }
    pressed
}

/// Colours of the cube for the window background.
struct CubeColors {
    face: Color32,
    edge: Color32,
    text: Color32,
    hover: Color32,
    button: Color32,
}

impl CubeColors {
    fn new(pal: &Palette) -> Self {
        if luminance(pal.background) < 0.25 {
            Self {
                face: Color32::from_rgb(74, 82, 96),
                edge: Color32::from_rgb(150, 162, 182),
                text: Color32::from_rgb(232, 236, 242),
                hover: Color32::from_rgb(64, 140, 230),
                button: Color32::from_rgb(170, 180, 196),
            }
        } else {
            Self {
                face: Color32::from_rgb(236, 240, 246),
                edge: Color32::from_rgb(120, 132, 152),
                text: Color32::from_rgb(36, 44, 58),
                hover: Color32::from_rgb(90, 160, 240),
                button: Color32::from_rgb(90, 102, 122),
            }
        }
    }
}

fn shade(c: Color32, f: f32) -> Color32 {
    let f = f.clamp(0.0, 1.5);
    let m = |v: u8| ((v as f32) * f).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(m(c.r()), m(c.g()), m(c.b()))
}

fn draw(painter: &egui::Painter, b: &Basis, center: Pos2, buttons: &[(Button, Rect); 3], target: Option<Target>, pal: &Palette) {
    let colors = CubeColors::new(pal);
    let hovered = match target {
        Some(Target::Region(r)) => Some(r),
        _ => None,
    };
    let inner = 1.0 - 2.0 * BAND;
    let cuts = [-1.0, -inner, inner, 1.0];
    // Faces seen from the eye (the cube is convex: no sorting needed).
    for axis in 0..3 {
        for sign in [-1i8, 1] {
            let mut n = DVec3::ZERO;
            n[axis] = sign as f64;
            let facing = n.dot(b.toward_eye);
            if facing <= 0.02 {
                continue;
            }
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let point = |a: f64, c: f64| {
                let mut p = n;
                p[u] = a;
                p[v] = c;
                to_screen(b, center, HALF, p)
            };
            // Light from above and slightly from the front right.
            let light = DVec3::new(0.35, -0.45, 0.82).normalize();
            let face = shade(colors.face, 0.8 + 0.26 * n.dot(light) as f32);
            // The face in one piece (no seams), then the hovered part of it.
            let outline = vec![point(-1.0, -1.0), point(1.0, -1.0), point(1.0, 1.0), point(-1.0, 1.0)];
            painter.add(Shape::convex_polygon(outline.clone(), face, Stroke::NONE));
            for i in 0..3 {
                for j in 0..3 {
                    let mut signs = [0i8; 3];
                    signs[axis] = sign;
                    signs[u] = [-1, 0, 1][i];
                    signs[v] = [-1, 0, 1][j];
                    if hovered == Some(CubeRegion(signs)) {
                        let quad = vec![point(cuts[i], cuts[j]), point(cuts[i + 1], cuts[j]), point(cuts[i + 1], cuts[j + 1]), point(cuts[i], cuts[j + 1])];
                        painter.add(Shape::convex_polygon(quad, colors.hover, Stroke::NONE));
                    }
                }
            }
            painter.add(Shape::closed_line(outline, Stroke::new(1.0, colors.edge)));
            if facing > 0.22 {
                let region = CubeRegion({
                    let mut s = [0i8; 3];
                    s[axis] = sign;
                    s
                });
                let alpha = ((facing - 0.22) / 0.2).clamp(0.0, 1.0) as f32;
                // As large as fits across the face (narrow faces seen at an angle get smaller text).
                // The horizontal chord through the face's centre: the face is the
                // parallelogram centre ± a ± b on screen.
                let mid = point(0.0, 0.0);
                let (a, b) = (point(1.0, 0.0) - mid, point(0.0, 1.0) - mid);
                let det = (a.x * b.y - a.y * b.x).abs();
                let across = 2.0 * det / a.y.abs().max(b.y.abs()).max(1e-3);
                let mut size = 11.5;
                let width = painter.layout_no_wrap(region.face_label().into(), FontId::proportional(size), colors.text).size().x;
                if width > 0.84 * across {
                    size = (size * 0.84 * across / width).max(7.0);
                }
                painter.text(point(0.0, 0.0), Align2::CENTER_CENTER, region.face_label(), FontId::proportional(size), colors.text.gamma_multiply(alpha));
            }
        }
    }
    for (button, r) in buttons {
        let hot = target == Some(Target::Button(*button));
        if hot {
            painter.rect_filled(*r, 3.0, colors.hover.gamma_multiply(0.35));
        }
        let col = if hot { colors.text } else { colors.button };
        let st = Stroke::new(1.3, col);
        let c = r.center();
        match button {
            Button::Home => {
                // A house: roof and walls.
                let roof = vec![c + vec2(-6.0, -0.5), c + vec2(0.0, -6.0), c + vec2(6.0, -0.5)];
                painter.add(Shape::line(roof, st));
                let walls = vec![c + vec2(-4.0, -2.0), c + vec2(-4.0, 5.0), c + vec2(4.0, 5.0), c + vec2(4.0, -2.0)];
                painter.add(Shape::line(walls, st));
                painter.line_segment([c + vec2(-1.2, 5.0), c + vec2(-1.2, 1.5)], st);
                painter.line_segment([c + vec2(1.2, 5.0), c + vec2(1.2, 1.5)], st);
                painter.line_segment([c + vec2(-1.2, 1.5), c + vec2(1.2, 1.5)], st);
            }
            Button::TurnLeft | Button::TurnRight => {
                // A curved arrow around the vertical axis.
                let dir = if *button == Button::TurnLeft { -1.0 } else { 1.0 };
                let pts: Vec<Pos2> = (0..=10)
                    .map(|k| {
                        let a = std::f32::consts::PI * (0.15 + 0.7 * k as f32 / 10.0);
                        c + vec2(-dir * 7.0 * a.cos(), 3.0 - 5.0 * a.sin())
                    })
                    .collect();
                let end = *pts.last().unwrap_or(&c);
                painter.add(Shape::line(pts, st));
                let head = vec2(dir * 3.2, 0.0);
                painter.line_segment([end, end - head + vec2(0.0, -2.6)], st);
                painter.line_segment([end, end - head + vec2(0.0, 2.6)], st);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn basis(yaw: f64, pitch: f64) -> Basis {
        let mut c = Camera::default();
        c.set_view(yaw, pitch);
        c.basis()
    }

    fn close(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    #[test]
    fn faces_give_the_standard_views() {
        // The same angles as the plan and the two elevations (ViewPlane::camera_angles).
        assert!(close(CubeRegion::TOP.camera_angles(), (-90.0, 90.0)));
        assert!(close(CubeRegion::FRONT.camera_angles(), (-90.0, 0.0)));
        assert!(close(CubeRegion::RIGHT.camera_angles(), (0.0, 0.0)));
        assert!(close(CubeRegion::BACK.camera_angles(), (90.0, 0.0)));
        assert!(close(CubeRegion::LEFT.camera_angles(), (180.0, 0.0)));
        assert!(close(CubeRegion::BOTTOM.camera_angles(), (-90.0, -90.0)));
        // Edges look from between two sides, corners from three.
        assert!(close(CubeRegion([1, -1, 0]).camera_angles(), (-45.0, 0.0)));
        let (yaw, pitch) = CubeRegion([1, -1, 1]).camera_angles();
        assert!((yaw + 45.0).abs() < 1e-9 && (pitch - (1.0f64 / 3f64.sqrt()).asin().to_degrees()).abs() < 1e-9);
        assert_eq!(CubeRegion([1, -1, 1]).name(), "Top front right corner");
        assert_eq!(CubeRegion([-1, 0, 1]).name(), "Top left edge");
        assert_eq!(CubeRegion::FRONT.name(), "Front");
        assert_eq!(CubeRegion::FRONT.looking_along(), "+Y");
    }

    #[test]
    fn clicking_the_cube_picks_face_edge_and_corner() {
        let c = pos2(100.0, 100.0);
        // Looking at the front: the middle is the front face, the band at the top
        // its top edge, the top-right corner of the square the corner.
        let b = basis(-90.0, 0.0);
        assert_eq!(hit(&b, c, HALF, c), Some(CubeRegion::FRONT));
        assert_eq!(hit(&b, c, HALF, c + vec2(0.0, -0.9 * HALF)), Some(CubeRegion([0, -1, 1])));
        assert_eq!(hit(&b, c, HALF, c + vec2(0.9 * HALF, -0.9 * HALF)), Some(CubeRegion([1, -1, 1])));
        assert_eq!(hit(&b, c, HALF, c + vec2(-0.9 * HALF, 0.0)), Some(CubeRegion([-1, -1, 0])));
        assert_eq!(hit(&b, c, HALF, c + vec2(1.2 * HALF, 0.0)), None);
        // From above: X right, Y up on screen.
        let b = basis(-90.0, 90.0);
        assert_eq!(hit(&b, c, HALF, c), Some(CubeRegion::TOP));
        assert_eq!(hit(&b, c, HALF, c + vec2(0.9 * HALF, 0.0)), Some(CubeRegion([1, 0, 1])));
        assert_eq!(hit(&b, c, HALF, c + vec2(0.0, 0.9 * HALF)), Some(CubeRegion([0, -1, 1])));
        // In the default three-quarter view the centre of the cube is the
        // corner nearest the eye, and the face labels sit where they are drawn.
        let b = basis(HOME.0, HOME.1);
        assert_eq!(hit(&b, c, HALF, c), Some(CubeRegion([1, -1, 1])));
        for face in [CubeRegion::TOP, CubeRegion::FRONT, CubeRegion::RIGHT] {
            let at = to_screen(&b, c, HALF, face.direction());
            assert_eq!(hit(&b, c, HALF, at), Some(face), "{}", face.name());
        }
    }

    #[test]
    fn a_click_turns_the_camera_to_the_picked_side() {
        let c = pos2(0.0, 0.0);
        let mut cam = Camera::default();
        let picked = hit(&cam.basis(), c, HALF, to_screen(&cam.basis(), c, HALF, CubeRegion::RIGHT.direction())).unwrap();
        let (yaw, pitch) = picked.camera_angles();
        cam.set_view(yaw, pitch);
        // The camera now looks along −X: the right side faces the eye.
        assert!((cam.basis().toward_eye - DVec3::X).length() < 1e-9);
        assert!(close(angles_for(cam.basis().toward_eye), (0.0, 0.0)));
    }

    #[test]
    fn every_visible_region_can_be_clicked() {
        let rect = Rect::from_min_size(pos2(10.0, 20.0), vec2(800.0, 600.0));
        let (_, center, _) = layout(rect);
        for (yaw, pitch) in [HOME, (130.0, -20.0), (-90.0, 0.0), (10.0, 70.0)] {
            let mut cam = Camera::default();
            cam.set_view(yaw, pitch);
            let b = cam.basis();
            let mut seen = 0;
            for x in -1i8..=1 {
                for y in -1i8..=1 {
                    for z in -1i8..=1 {
                        let r = CubeRegion([x, y, z]);
                        // Visible when one of its faces turns towards the eye.
                        if r.0 == [0; 3] || !(0..3).any(|k| r.0[k] as f64 * b.toward_eye[k] > 0.05) {
                            continue;
                        }
                        let at = region_point(&cam, rect, r);
                        assert_eq!(hit(&b, center, HALF, at), Some(r), "{} from ({yaw}, {pitch})", r.name());
                        seen += 1;
                    }
                }
            }
            assert!(seen >= 9, "{seen} regions from ({yaw}, {pitch})");
        }
    }

    #[test]
    fn turns_take_the_short_way_round() {
        assert!((lerp_angle(170.0, -170.0, 0.5) - 180.0).abs() < 1e-9);
        assert!((lerp_angle(-60.0, 30.0, 1.0) - 30.0).abs() < 1e-9);
        assert!((lerp_angle(10.0, -10.0, 0.5)).abs() < 1e-9);
    }
}
