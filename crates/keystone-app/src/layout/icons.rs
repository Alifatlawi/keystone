//! Procedurally drawn toolbar icons.
//!
//! Every icon is original artwork built from egui painter primitives (lines,
//! polylines, circles, rectangles, convex polygons and meshes) on a 20×20
//! design grid that is scaled to the target rectangle. No bitmaps and no text
//! glyphs are used, apart from the tiny ASCII axis letters on the plane views.

use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Mesh, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2, Visuals, WidgetInfo,
};
use std::f32::consts::PI;

/// Every icon of the workbench toolbars and tool strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    New,
    Open,
    Save,
    Undo,
    Redo,
    Lock,
    Unlock,
    Run,
    ZoomWindow,
    ZoomIn,
    ZoomOut,
    Fit,
    PreviousView,
    Pan,
    View3D,
    ViewXY,
    ViewXZ,
    ViewYZ,
    SetViewAngles,
    Perspective,
    GridUp,
    GridDown,
    Solid,
    Wireframe,
    Transparent,
    FlyThrough,
    Undeformed,
    Deformed,
    ForceDiagram,
    Reactions,
    ModeShape,
    Tables,
    Layout1,
    Layout2,
    Layout4,
    Select,
    DrawJoint,
    DrawFrame,
    DrawArea,
    DrawLoadArea,
    QuickDraw,
    SelectAll,
    PreviousSelection,
    ClearSelection,
    WindowCrossing,
    SnapJoints,
    SnapGrid,
    SnapEndsMid,
    SnapIntersections,
    SnapPerpendicular,
    SnapOnLine,
    SnapAreaMid,
    SnapGuides,
    SupportFixed,
    SupportPinned,
    SupportRoller,
    SupportFree,
    Materials,
    FrameSections,
    ShellSections,
    LoadPatterns,
    LoadCases,
    Combinations,
    Spectrum,
    Diaphragm,
    Divide,
    Replicate,
    Move,
    Mirror,
    Extrude,
    Options,
    Help,
    WindowMaximize,
    WindowRestore,
    WindowClose,
}

impl Icon {
    /// All icons, in toolbar order.
    pub const ALL: [Icon; 75] = [
        Icon::New,
        Icon::Open,
        Icon::Save,
        Icon::Undo,
        Icon::Redo,
        Icon::Lock,
        Icon::Unlock,
        Icon::Run,
        Icon::ZoomWindow,
        Icon::ZoomIn,
        Icon::ZoomOut,
        Icon::Fit,
        Icon::PreviousView,
        Icon::Pan,
        Icon::View3D,
        Icon::ViewXY,
        Icon::ViewXZ,
        Icon::ViewYZ,
        Icon::SetViewAngles,
        Icon::Perspective,
        Icon::GridUp,
        Icon::GridDown,
        Icon::Solid,
        Icon::Wireframe,
        Icon::Transparent,
        Icon::FlyThrough,
        Icon::Undeformed,
        Icon::Deformed,
        Icon::ForceDiagram,
        Icon::Reactions,
        Icon::ModeShape,
        Icon::Tables,
        Icon::Layout1,
        Icon::Layout2,
        Icon::Layout4,
        Icon::Select,
        Icon::DrawJoint,
        Icon::DrawFrame,
        Icon::DrawArea,
        Icon::DrawLoadArea,
        Icon::QuickDraw,
        Icon::SelectAll,
        Icon::PreviousSelection,
        Icon::ClearSelection,
        Icon::WindowCrossing,
        Icon::SnapJoints,
        Icon::SnapGrid,
        Icon::SnapEndsMid,
        Icon::SnapIntersections,
        Icon::SnapPerpendicular,
        Icon::SnapOnLine,
        Icon::SnapAreaMid,
        Icon::SnapGuides,
        Icon::SupportFixed,
        Icon::SupportPinned,
        Icon::SupportRoller,
        Icon::SupportFree,
        Icon::Materials,
        Icon::FrameSections,
        Icon::ShellSections,
        Icon::LoadPatterns,
        Icon::LoadCases,
        Icon::Combinations,
        Icon::Spectrum,
        Icon::Diaphragm,
        Icon::Divide,
        Icon::Replicate,
        Icon::Move,
        Icon::Mirror,
        Icon::Extrude,
        Icon::Options,
        Icon::Help,
        Icon::WindowMaximize,
        Icon::WindowRestore,
        Icon::WindowClose,
    ];

    /// Stable identifier, also used as the default accessible label.
    pub fn name(&self) -> &'static str {
        match self {
            Icon::New => "New",
            Icon::Open => "Open",
            Icon::Save => "Save",
            Icon::Undo => "Undo",
            Icon::Redo => "Redo",
            Icon::Lock => "Lock",
            Icon::Unlock => "Unlock",
            Icon::Run => "Run",
            Icon::ZoomWindow => "Zoom window",
            Icon::ZoomIn => "Zoom in",
            Icon::ZoomOut => "Zoom out",
            Icon::Fit => "Fit",
            Icon::PreviousView => "Previous view",
            Icon::Pan => "Pan",
            Icon::View3D => "3D",
            Icon::ViewXY => "XY",
            Icon::ViewXZ => "XZ",
            Icon::ViewYZ => "YZ",
            Icon::SetViewAngles => "Set view angles",
            Icon::Perspective => "Perspective",
            Icon::GridUp => "Grid up",
            Icon::GridDown => "Grid down",
            Icon::Solid => "Solid",
            Icon::Wireframe => "Wireframe",
            Icon::Transparent => "Transparent",
            Icon::FlyThrough => "Fly through",
            Icon::Undeformed => "Undeformed",
            Icon::Deformed => "Deformed",
            Icon::ForceDiagram => "Force diagram",
            Icon::Reactions => "Reactions",
            Icon::ModeShape => "Mode shape",
            Icon::Tables => "Tables",
            Icon::Layout1 => "One window",
            Icon::Layout2 => "Two windows",
            Icon::Layout4 => "Four windows",
            Icon::Select => "Select",
            Icon::DrawJoint => "Draw joint",
            Icon::DrawFrame => "Draw frame",
            Icon::DrawArea => "Draw area",
            Icon::DrawLoadArea => "Draw floor load area",
            Icon::QuickDraw => "Quick draw on the grid",
            Icon::SelectAll => "Select all",
            Icon::PreviousSelection => "Previous selection",
            Icon::ClearSelection => "Clear selection",
            Icon::WindowCrossing => "Crossing window",
            Icon::SnapJoints => "Snap to joints",
            Icon::SnapGrid => "Snap to grid",
            Icon::SnapEndsMid => "Snap to ends and midpoints",
            Icon::SnapIntersections => "Snap to intersections",
            Icon::SnapPerpendicular => "Snap perpendicular",
            Icon::SnapOnLine => "Snap on frames",
            Icon::SnapAreaMid => "Snap to edge midpoints",
            Icon::SnapGuides => "Snap to guides",
            Icon::SupportFixed => "Fixed support",
            Icon::SupportPinned => "Pinned support",
            Icon::SupportRoller => "Roller support",
            Icon::SupportFree => "Free joint",
            Icon::Materials => "Materials",
            Icon::FrameSections => "Frame sections",
            Icon::ShellSections => "Shell sections",
            Icon::LoadPatterns => "Load patterns",
            Icon::LoadCases => "Load cases",
            Icon::Combinations => "Combinations",
            Icon::Spectrum => "Response spectrum",
            Icon::Diaphragm => "Diaphragm",
            Icon::Divide => "Divide",
            Icon::Replicate => "Replicate",
            Icon::Move => "Move",
            Icon::Mirror => "Mirror",
            Icon::Extrude => "Extrude",
            Icon::Options => "Options",
            Icon::Help => "Help",
            Icon::WindowMaximize => "Maximise window",
            Icon::WindowRestore => "Restore windows",
            Icon::WindowClose => "Close window",
        }
    }
}

/// Colours an icon is painted with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconStyle {
    /// Main outline colour.
    pub fg: Color32,
    /// Highlight colour (the "action" part of an icon).
    pub accent: Color32,
    /// Secondary detail (hatching, reference geometry, hidden edges).
    pub muted: Color32,
}

impl IconStyle {
    /// Picks colours that read well on the panel background of `visuals`
    /// (the near-black dark theme as well as the light theme).
    pub fn from_visuals(visuals: &Visuals) -> Self {
        if visuals.dark_mode {
            Self {
                fg: Color32::from_gray(222),
                accent: Color32::from_rgb(92, 172, 255),
                muted: Color32::from_gray(128),
            }
        } else {
            Self {
                fg: Color32::from_gray(40),
                accent: Color32::from_rgb(16, 104, 204),
                muted: Color32::from_gray(140),
            }
        }
    }

    /// The same style, faded for a disabled control.
    pub fn disabled(&self) -> Self {
        Self { fg: self.fg.gamma_multiply(0.35), accent: self.accent.gamma_multiply(0.35), muted: self.muted.gamma_multiply(0.35) }
    }
}

type P = (f32, f32);

/// Maps 20×20 design-grid coordinates to screen points and draws with a
/// consistent stroke weight.
struct Pen<'a> {
    painter: &'a Painter,
    origin: Pos2,
    s: f32,
    w: f32,
    flip: bool,
}

impl Pen<'_> {
    fn p(&self, (x, y): P) -> Pos2 {
        let x = if self.flip { 20.0 - x } else { x };
        self.origin + Vec2::new(x, y) * self.s
    }

    fn pts(&self, pts: &[P]) -> Vec<Pos2> {
        pts.iter().map(|&q| self.p(q)).collect()
    }

    fn stroke(&self, c: Color32) -> Stroke {
        Stroke::new(self.w, c)
    }

    fn line(&self, pts: &[P], c: Color32) {
        self.line_w(pts, c, 1.0);
    }

    fn line_w(&self, pts: &[P], c: Color32, mul: f32) {
        self.painter.add(Shape::line(self.pts(pts), Stroke::new(self.w * mul, c)));
    }

    fn closed(&self, pts: &[P], c: Color32) {
        self.painter.add(Shape::closed_line(self.pts(pts), self.stroke(c)));
    }

    fn fill(&self, pts: &[P], c: Color32) {
        self.painter.add(Shape::convex_polygon(self.pts(pts), c, Stroke::NONE));
    }

    fn fill_closed(&self, pts: &[P], fill: Color32, c: Color32) {
        self.fill(pts, fill);
        self.closed(pts, c);
    }

    /// Fills an arbitrary (possibly concave) polygon given as triangles, then
    /// strokes its outline thinly so the edge is anti-aliased.
    fn mesh(&self, pts: &[P], tris: &[[u32; 3]], c: Color32) {
        let mut mesh = Mesh::default();
        for &q in pts {
            mesh.colored_vertex(self.p(q), c);
        }
        for t in tris {
            mesh.add_triangle(t[0], t[1], t[2]);
        }
        self.painter.add(Shape::mesh(mesh));
        self.painter.add(Shape::closed_line(self.pts(pts), Stroke::new((0.6 * self.s).max(0.5), c)));
    }

    fn dashed(&self, pts: &[P], c: Color32) {
        let s = self.s;
        self.painter.extend(Shape::dashed_line(&self.pts(pts), self.stroke(c), 2.2 * s, 1.6 * s));
    }

    fn dashed_w(&self, pts: &[P], c: Color32, mul: f32) {
        let s = self.s;
        self.painter.extend(Shape::dashed_line(&self.pts(pts), Stroke::new(self.w * mul, c), 2.2 * s, 1.6 * s));
    }

    fn rect(&self, (x0, y0): P, (x1, y1): P, c: Color32) {
        self.closed(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], c);
    }

    fn rect_fill(&self, (x0, y0): P, (x1, y1): P, c: Color32) {
        let r = Rect::from_two_pos(self.p((x0, y0)), self.p((x1, y1)));
        self.painter.rect_filled(r, CornerRadius::ZERO, c);
    }

    fn dashed_rect(&self, (x0, y0): P, (x1, y1): P, c: Color32) {
        self.dashed(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)], c);
    }

    fn circle(&self, c: P, r: f32, col: Color32) {
        self.painter.circle_stroke(self.p(c), r * self.s, self.stroke(col));
    }

    fn circle_w(&self, c: P, r: f32, col: Color32, mul: f32) {
        self.painter.circle_stroke(self.p(c), r * self.s, Stroke::new(self.w * mul, col));
    }

    fn dot(&self, c: P, r: f32, col: Color32) {
        self.painter.circle_filled(self.p(c), r * self.s, col);
    }

    /// Points of an arc (degrees, measured clockwise on screen from +x).
    fn arc_pts(c: P, r: f32, a0: f32, a1: f32) -> Vec<P> {
        let n = (((a1 - a0).abs() / 12.0).ceil() as usize).max(2);
        (0..=n)
            .map(|i| {
                let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
                (c.0 + r * a.cos(), c.1 + r * a.sin())
            })
            .collect()
    }

    fn arc(&self, c: P, r: f32, a0: f32, a1: f32, col: Color32) {
        self.line(&Self::arc_pts(c, r, a0, a1), col);
    }

    /// Filled arrow head with its tip at `tip`, pointing along `dir`.
    fn head_sized(&self, tip: P, dir: P, len: f32, half: f32, c: Color32) {
        let l = (dir.0 * dir.0 + dir.1 * dir.1).sqrt();
        let (dx, dy) = (dir.0 / l, dir.1 / l);
        let b = (tip.0 - dx * len, tip.1 - dy * len);
        let (nx, ny) = (-dy * half, dx * half);
        self.fill(&[tip, (b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny)], c);
    }

    fn head(&self, tip: P, dir: P, c: Color32) {
        self.head_sized(tip, dir, 4.2, 2.6, c);
    }

    /// Straight arrow from `a` to `b` with a filled head at `b`.
    fn arrow(&self, a: P, b: P, c: Color32) {
        self.arrow_sized(a, b, 4.2, 2.6, c);
    }

    fn arrow_sized(&self, a: P, b: P, len: f32, half: f32, c: Color32) {
        let d = (b.0 - a.0, b.1 - a.1);
        let l = (d.0 * d.0 + d.1 * d.1).sqrt();
        let e = (b.0 - d.0 / l * len * 0.8, b.1 - d.1 / l * len * 0.8);
        self.line(&[a, e], c);
        self.head_sized(b, d, len, half, c);
    }

    fn plus(&self, c: P, arm: f32, col: Color32) {
        self.line(&[(c.0 - arm, c.1), (c.0 + arm, c.1)], col);
        self.line(&[(c.0, c.1 - arm), (c.0, c.1 + arm)], col);
    }

    /// 45° hatching clipped to an axis-aligned rectangle.
    fn hatch(&self, (x0, y0): P, (x1, y1): P, spacing: f32, col: Color32, mul: f32) {
        let mut c = x0 + y0 + spacing * 0.5;
        while c < x1 + y1 {
            let xa = x0.max(c - y1);
            let xb = x1.min(c - y0);
            if xb > xa {
                self.line_w(&[(xa, c - xa), (xb, c - xb)], col, mul);
            }
            c += spacing;
        }
    }

    /// Ground line with short hatch strokes below it.
    fn ground(&self, x0: f32, x1: f32, y: f32, line: Color32, hatch: Color32) {
        self.line(&[(x0, y), (x1, y)], line);
        let mut x = x0 + 2.2;
        while x <= x1 + 0.01 {
            self.line_w(&[(x, y + 0.9), (x - 2.6, y + 3.5)], hatch, 0.8);
            x += 3.0;
        }
    }

    fn letter(&self, at: P, text: &str, col: Color32) {
        self.painter.text(self.p(at), Align2::CENTER_CENTER, text, FontId::proportional(11.0 * self.s), col);
    }
}

fn lighten(c: Color32, t: f32) -> Color32 {
    c.lerp_to_gamma(Color32::WHITE, t)
}

fn darken(c: Color32, t: f32) -> Color32 {
    c.lerp_to_gamma(Color32::BLACK, t)
}

/// Paints `icon` into `rect` (square; the shorter side is used if not).
pub fn paint_icon(painter: &Painter, rect: Rect, icon: Icon, style: &IconStyle) {
    let side = rect.width().min(rect.height());
    let s = side / 20.0;
    let origin = rect.center() - Vec2::splat(side / 2.0);
    let mut pen = Pen { painter, origin, s, w: (1.4 * s).max(1.0), flip: false };
    let IconStyle { fg, accent, muted } = *style;
    let tint = accent.gamma_multiply(0.3);

    match icon {
        Icon::New => {
            pen.closed(&[(4.5, 2.0), (11.5, 2.0), (15.5, 6.0), (15.5, 18.0), (4.5, 18.0)], fg);
            pen.line(&[(11.5, 2.0), (11.5, 6.0), (15.5, 6.0)], fg);
            pen.plus((10.0, 12.5), 3.0, accent);
        }
        Icon::Open => {
            pen.line(&[(2.0, 16.0), (2.0, 4.0), (7.0, 4.0), (9.0, 6.0), (16.0, 6.0), (16.0, 9.0)], fg);
            pen.fill_closed(&[(2.0, 16.0), (5.0, 9.0), (18.5, 9.0), (15.5, 16.0)], tint, fg);
        }
        Icon::Save => {
            pen.closed(&[(3.0, 3.0), (14.0, 3.0), (17.0, 6.0), (17.0, 17.0), (3.0, 17.0)], fg);
            pen.rect((6.5, 3.0), (12.5, 7.5), fg);
            pen.fill_closed(&[(6.0, 11.0), (14.0, 11.0), (14.0, 17.0), (6.0, 17.0)], tint, accent);
        }
        Icon::Undo | Icon::Redo => {
            pen.flip = icon == Icon::Redo;
            let mut pts = vec![(5.5, 7.5), (11.5, 7.5)];
            pts.extend(Pen::arc_pts((11.5, 12.0), 4.5, -90.0, 90.0));
            pts.push((7.0, 16.5));
            pen.line(&pts, fg);
            pen.head_sized((1.8, 7.5), (-1.0, 0.0), 4.6, 3.2, accent);
        }
        Icon::Lock | Icon::Unlock => {
            if icon == Icon::Lock {
                let mut pts = vec![(6.5, 10.0)];
                pts.extend(Pen::arc_pts((10.0, 7.0), 3.5, 180.0, 360.0));
                pts.push((13.5, 10.0));
                pen.line(&pts, fg);
            } else {
                let mut pts = vec![(13.5, 10.0)];
                pts.extend(Pen::arc_pts((10.0, 4.6), 3.5, 0.0, -180.0));
                pts.push((6.5, 5.6));
                pen.line(&pts, fg);
            }
            pen.fill_closed(&[(4.0, 10.0), (16.0, 10.0), (16.0, 18.0), (4.0, 18.0)], tint, fg);
            pen.dot((10.0, 13.2), 1.5, accent);
            pen.line(&[(10.0, 13.2), (10.0, 16.0)], accent);
        }
        Icon::Run => {
            pen.fill_closed(&[(6.0, 3.5), (16.5, 10.0), (6.0, 16.5)], accent, accent);
        }
        Icon::ZoomWindow | Icon::ZoomIn | Icon::ZoomOut | Icon::PreviousView => {
            pen.circle((8.5, 8.5), 5.8, fg);
            pen.line_w(&[(12.8, 12.8), (17.8, 17.8)], fg, 1.7);
            match icon {
                Icon::ZoomWindow => pen.rect((6.0, 6.5), (11.0, 10.5), accent),
                Icon::ZoomIn => pen.plus((8.5, 8.5), 3.0, accent),
                Icon::ZoomOut => pen.line(&[(5.5, 8.5), (11.5, 8.5)], accent),
                _ => pen.line(&[(10.0, 5.5), (7.0, 8.5), (10.0, 11.5)], accent),
            }
        }
        Icon::Fit => {
            for (a, b, c) in [
                ((2.0, 6.0), (2.0, 2.0), (6.0, 2.0)),
                ((14.0, 2.0), (18.0, 2.0), (18.0, 6.0)),
                ((18.0, 14.0), (18.0, 18.0), (14.0, 18.0)),
                ((6.0, 18.0), (2.0, 18.0), (2.0, 14.0)),
            ] {
                pen.line(&[a, b, c], fg);
            }
            pen.fill_closed(&[(7.0, 7.0), (13.0, 7.0), (13.0, 13.0), (7.0, 13.0)], tint, accent);
        }
        Icon::Pan => {
            pen.line(&[(10.0, 5.0), (10.0, 15.0)], fg);
            pen.line(&[(5.0, 10.0), (15.0, 10.0)], fg);
            pen.head((10.0, 1.5), (0.0, -1.0), fg);
            pen.head((10.0, 18.5), (0.0, 1.0), fg);
            pen.head((1.5, 10.0), (-1.0, 0.0), fg);
            pen.head((18.5, 10.0), (1.0, 0.0), fg);
            pen.dot((10.0, 10.0), 1.6, accent);
        }
        Icon::View3D => {
            let (t, ur, lr, b, ll, ul, c) =
                ((10.0, 2.0), (17.0, 6.0), (17.0, 14.0), (10.0, 18.0), (3.0, 14.0), (3.0, 6.0), (10.0, 10.0));
            pen.fill(&[t, ur, c, ul], tint);
            pen.closed(&[t, ur, lr, b, ll, ul], fg);
            pen.line(&[ul, c, ur], fg);
            pen.line(&[c, b], fg);
        }
        Icon::ViewXY | Icon::ViewXZ | Icon::ViewYZ => {
            let (h, v) = match icon {
                Icon::ViewXY => ("x", "y"),
                Icon::ViewXZ => ("x", "z"),
                _ => ("y", "z"),
            };
            let o = (3.5, 16.5);
            pen.fill(&[o, (3.5, 10.0), (10.0, 10.0), (10.0, 16.5)], tint);
            pen.arrow(o, (13.5, 16.5), fg);
            pen.arrow(o, (3.5, 7.6), fg);
            pen.letter((17.0, 15.3), h, accent);
            pen.letter((3.8, 2.6), v, accent);
        }
        Icon::SetViewAngles => {
            let o = (3.0, 16.5);
            let r = 11.0;
            let mut wedge = vec![o];
            wedge.extend(Pen::arc_pts(o, r, -50.0, 0.0));
            pen.fill(&wedge, tint);
            pen.arc(o, r, -50.0, 0.0, accent);
            pen.line(&[o, (18.0, 16.5)], fg);
            let a = (-50.0f32).to_radians();
            pen.line(&[o, (o.0 + 15.0 * a.cos(), o.1 + 15.0 * a.sin())], fg);
            pen.dot(o, 1.5, fg);
        }
        Icon::Perspective => {
            // Looking down a tunnel: near frame, far frame, converging edges.
            let (n0, n1) = ((2.0, 3.0), (18.0, 17.0));
            let (f0, f1) = ((7.5, 7.5), (12.5, 12.5));
            pen.fill(&[f0, (f1.0, f0.1), f1, (f0.0, f1.1)], tint);
            for (a, b) in [(n0, f0), ((n1.0, n0.1), (f1.0, f0.1)), (n1, f1), ((n0.0, n1.1), (f0.0, f1.1))] {
                pen.line(&[a, b], fg);
            }
            pen.rect(f0, f1, accent);
            pen.rect(n0, n1, fg);
        }
        Icon::GridUp | Icon::GridDown => {
            let plane = [(2.0, 17.0), (6.0, 12.0), (18.0, 12.0), (14.0, 17.0)];
            pen.fill_closed(&plane, tint, fg);
            pen.line(&[(4.0, 14.5), (16.0, 14.5)], muted);
            pen.line(&[(8.0, 17.0), (12.0, 12.0)], muted);
            if icon == Icon::GridUp {
                pen.arrow((10.0, 9.5), (10.0, 1.5), accent);
            } else {
                pen.arrow((10.0, 1.5), (10.0, 10.0), accent);
            }
        }
        Icon::Solid | Icon::Wireframe | Icon::Transparent => {
            // Oblique cube: front square and a back square shifted up-right.
            let (f0, f1, f2, f3) = ((3.0, 7.0), (13.0, 7.0), (13.0, 17.0), (3.0, 17.0));
            let (b0, b1, b2, b3) = ((7.0, 3.0), (17.0, 3.0), (17.0, 13.0), (7.0, 13.0));
            match icon {
                Icon::Solid => {
                    pen.fill(&[f0, f1, f2, f3], accent);
                    pen.fill(&[f0, b0, b1, f1], lighten(accent, 0.45));
                    pen.fill(&[f1, b1, b2, f2], darken(accent, 0.35));
                }
                Icon::Transparent => {
                    pen.fill(&[f0, f1, f2, f3], tint);
                    pen.fill(&[f0, b0, b1, f1], tint);
                    pen.fill(&[f1, b1, b2, f2], tint);
                    pen.dashed(&[b0, b3, b2], muted);
                    pen.dashed(&[b3, f3], muted);
                }
                _ => {
                    pen.line(&[b0, b3, b2], fg);
                    pen.line(&[b3, f3], fg);
                }
            }
            pen.closed(&[f0, f1, f2, f3], fg);
            pen.line(&[f0, b0, b1, f1], fg);
            pen.line(&[b1, b2, f2], fg);
        }
        Icon::FlyThrough => {
            pen.dashed(&[(2.5, 18.0), (4.0, 15.0), (6.5, 12.8), (9.0, 11.5)], muted);
            let pts = [(18.0, 2.0), (12.6, 15.0), (10.6, 9.4), (5.0, 7.4)];
            pen.mesh(&pts, &[[0, 1, 2], [0, 2, 3]], accent);
        }
        Icon::Undeformed => {
            pen.line(&[(4.0, 17.0), (4.0, 5.0), (16.0, 5.0), (16.0, 17.0)], fg);
            pen.line(&[(2.0, 17.0), (6.0, 17.0)], fg);
            pen.line(&[(14.0, 17.0), (18.0, 17.0)], fg);
            pen.dot((4.0, 5.0), 1.4, fg);
            pen.dot((16.0, 5.0), 1.4, fg);
        }
        Icon::Deformed => {
            pen.dashed_w(&[(4.0, 17.0), (4.0, 5.0), (16.0, 5.0), (16.0, 17.0)], muted, 0.7);
            let n = 12;
            let mut pts = Vec::new();
            for i in 0..=n {
                let h = i as f32 / n as f32;
                pts.push((4.0 - 1.4 * (PI * h).sin(), 17.0 - 12.0 * h));
            }
            for i in 1..=n {
                let t = i as f32 / n as f32;
                pts.push((4.0 + 12.0 * t, 5.0 + 4.0 * (PI * t).sin()));
            }
            for i in 1..=n {
                let h = 1.0 - i as f32 / n as f32;
                pts.push((16.0 + 1.4 * (PI * h).sin(), 17.0 - 12.0 * h));
            }
            pen.line(&pts, accent);
            pen.line(&[(2.0, 17.0), (6.0, 17.0)], fg);
            pen.line(&[(14.0, 17.0), (18.0, 17.0)], fg);
        }
        Icon::ForceDiagram => {
            let n = 16;
            let curve: Vec<P> = (0..=n)
                .map(|i| {
                    let t = i as f32 / n as f32;
                    (2.5 + 15.0 * t, 6.0 + 10.0 * 4.0 * t * (1.0 - t))
                })
                .collect();
            pen.fill(&curve, tint);
            for x in [6.25, 10.0, 13.75] {
                let t = (x - 2.5) / 15.0;
                pen.line_w(&[(x, 6.0), (x, 6.0 + 40.0 * t * (1.0 - t))], accent, 0.7);
            }
            pen.line(&curve, accent);
            pen.line_w(&[(2.0, 6.0), (18.0, 6.0)], fg, 1.2);
        }
        Icon::Reactions => {
            pen.line(&[(7.0, 2.0), (7.0, 8.0)], fg);
            pen.closed(&[(7.0, 8.0), (3.0, 13.5), (11.0, 13.5)], fg);
            pen.ground(2.0, 12.0, 13.5, fg, muted);
            pen.arrow((15.5, 18.0), (15.5, 3.0), accent);
        }
        Icon::ModeShape => {
            pen.line(&[(4.0, 18.0), (14.0, 18.0)], fg);
            pen.dashed(&[(7.0, 18.0), (7.0, 2.0)], muted);
            let n = 16;
            let x = |h: f32| 7.0 + 8.0 * (1.0 - (PI / 2.0 * h).cos());
            let pts: Vec<P> = (0..=n)
                .map(|i| {
                    let h = i as f32 / n as f32;
                    (x(h), 18.0 - 15.0 * h)
                })
                .collect();
            pen.line(&pts, accent);
            for h in [1.0 / 3.0, 2.0 / 3.0, 1.0] {
                pen.dot((x(h), 18.0 - 15.0 * h), 1.6, accent);
            }
        }
        Icon::Tables => {
            pen.rect_fill((2.0, 4.0), (18.0, 8.0), accent);
            pen.line_w(&[(2.0, 12.0), (18.0, 12.0)], muted, 0.8);
            pen.line_w(&[(8.0, 8.0), (8.0, 16.0)], muted, 0.8);
            pen.line_w(&[(13.0, 8.0), (13.0, 16.0)], muted, 0.8);
            pen.rect((2.0, 4.0), (18.0, 16.0), fg);
        }
        Icon::Layout1 | Icon::Layout2 | Icon::Layout4 => {
            let (a, b) = ((2.0, 3.0), (18.0, 17.0));
            match icon {
                Icon::Layout1 => pen.rect_fill(a, b, tint),
                Icon::Layout2 => {
                    pen.rect_fill(a, (10.0, 17.0), tint);
                    pen.line(&[(10.0, 3.0), (10.0, 17.0)], fg);
                }
                _ => {
                    pen.rect_fill(a, (10.0, 10.0), tint);
                    pen.line(&[(10.0, 3.0), (10.0, 17.0)], fg);
                    pen.line(&[(2.0, 10.0), (18.0, 10.0)], fg);
                }
            }
            pen.rect(a, b, fg);
        }
        Icon::Select => {
            let pts = [(5.0, 2.0), (5.0, 15.5), (8.4, 12.4), (10.9, 17.9), (13.1, 16.9), (10.6, 11.5), (15.0, 11.5)];
            pen.mesh(&pts, &[[0, 1, 2], [0, 2, 5], [0, 5, 6], [2, 3, 4], [2, 4, 5]], fg);
        }
        Icon::DrawJoint | Icon::DrawFrame | Icon::DrawArea => {
            match icon {
                Icon::DrawJoint => pen.dot((8.0, 12.0), 3.2, fg),
                Icon::DrawFrame => {
                    pen.line(&[(3.5, 16.5), (12.5, 7.5)], fg);
                    pen.dot((3.5, 16.5), 1.8, fg);
                    pen.dot((12.5, 7.5), 1.8, fg);
                }
                _ => {
                    let q = [(3.0, 9.5), (11.5, 9.5), (11.5, 17.5), (3.0, 17.5)];
                    pen.fill_closed(&q, tint, fg);
                    for c in q {
                        pen.dot(c, 1.5, fg);
                    }
                }
            }
            pen.plus((15.0, 5.0), 3.2, accent);
        }
        Icon::DrawLoadArea => {
            // A floor cell with its 45° load lines, the beams around it and
            // a load arrow.
            let q = [(2.5, 9.0), (14.5, 9.0), (14.5, 17.5), (2.5, 17.5)];
            pen.fill_closed(&q, tint, fg);
            pen.line_w(&[(2.5, 9.0), (6.75, 13.25), (10.25, 13.25), (14.5, 9.0)], muted, 0.9);
            pen.line_w(&[(2.5, 17.5), (6.75, 13.25)], muted, 0.9);
            pen.line_w(&[(14.5, 17.5), (10.25, 13.25)], muted, 0.9);
            pen.arrow((8.5, 1.5), (8.5, 7.5), accent);
            pen.plus((16.5, 4.0), 2.6, accent);
        }
        Icon::QuickDraw => {
            // Grid lines, one bay filled by a click: its beam and X braces.
            for x in [3.0, 10.0, 17.0] {
                pen.line_w(&[(x, 1.5), (x, 18.5)], muted, 0.9);
            }
            for y in [3.0, 10.0, 17.0] {
                pen.line_w(&[(1.5, y), (18.5, y)], muted, 0.9);
            }
            pen.line(&[(3.0, 10.0), (10.0, 10.0)], fg);
            pen.line(&[(3.0, 10.0), (10.0, 17.0)], accent);
            pen.line(&[(10.0, 10.0), (3.0, 17.0)], accent);
            pen.dot((14.5, 6.5), 1.6, accent);
        }
        Icon::SelectAll | Icon::PreviousSelection | Icon::ClearSelection => {
            pen.dashed_rect((2.0, 2.0), (18.0, 18.0), fg);
            match icon {
                Icon::SelectAll => {
                    let t = [(5.5, 14.5), (14.5, 14.5), (10.0, 6.0)];
                    pen.closed(&t, accent);
                    for c in t {
                        pen.dot(c, 1.5, accent);
                    }
                }
                Icon::PreviousSelection => pen.arrow((14.5, 10.0), (5.0, 10.0), accent),
                _ => {
                    pen.line(&[(6.5, 6.5), (13.5, 13.5)], accent);
                    pen.line(&[(13.5, 6.5), (6.5, 13.5)], accent);
                }
            }
        }
        Icon::WindowCrossing => {
            pen.line(&[(2.0, 17.0), (18.0, 3.0)], fg);
            pen.dot((2.0, 17.0), 1.4, fg);
            pen.dot((18.0, 3.0), 1.4, fg);
            pen.dashed_rect((7.0, 6.0), (15.0, 14.0), accent);
        }
        Icon::SnapJoints => {
            pen.line(&[(2.5, 17.5), (10.0, 10.0), (18.0, 10.0)], muted);
            pen.line(&[(10.0, 10.0), (10.0, 2.0)], muted);
            pen.rect((6.5, 6.5), (13.5, 13.5), accent);
            pen.dot((10.0, 10.0), 1.5, fg);
        }
        Icon::SnapGrid => {
            let g = [3.0, 7.67, 12.33, 17.0];
            for &x in &g {
                for &y in &g {
                    pen.dot((x, y), 1.1, muted);
                }
            }
            pen.rect((g[2] - 3.0, g[1] - 3.0), (g[2] + 3.0, g[1] + 3.0), accent);
            pen.dot((g[2], g[1]), 1.4, fg);
        }
        Icon::SnapEndsMid => {
            pen.line(&[(3.0, 16.0), (17.0, 4.0)], fg);
            pen.rect((1.3, 14.3), (4.7, 17.7), fg);
            pen.rect((15.3, 2.3), (18.7, 5.7), fg);
            pen.closed(&[(10.0, 6.0), (13.8, 12.8), (6.2, 12.8)], accent);
        }
        Icon::SnapIntersections => {
            pen.line(&[(3.0, 4.0), (17.0, 16.0)], fg);
            pen.line(&[(3.0, 16.0), (17.0, 4.0)], fg);
            pen.circle((10.0, 10.0), 3.8, accent);
        }
        Icon::SnapPerpendicular => {
            pen.line(&[(2.5, 16.0), (17.5, 16.0)], fg);
            pen.line(&[(9.0, 16.0), (9.0, 3.0)], muted);
            pen.dot((9.0, 3.5), 1.5, fg);
            pen.line(&[(9.0, 12.0), (13.0, 12.0), (13.0, 16.0)], accent);
        }
        Icon::SnapOnLine => {
            pen.line(&[(2.5, 15.0), (17.5, 5.0)], fg);
            pen.closed(&[(6.5, 6.5), (13.5, 6.5), (6.5, 13.5), (13.5, 13.5)], accent);
        }
        Icon::SnapAreaMid => {
            pen.fill_closed(&[(3.0, 4.0), (17.0, 4.0), (17.0, 16.0), (3.0, 16.0)], tint, muted);
            pen.line(&[(3.0, 16.0), (17.0, 16.0)], fg);
            pen.closed(&[(10.0, 9.0), (13.6, 14.6), (6.4, 14.6)], accent);
        }
        Icon::SnapGuides => {
            pen.dashed(&[(2.0, 7.0), (18.0, 7.0)], muted);
            pen.dashed(&[(12.0, 2.0), (12.0, 18.0)], muted);
            pen.closed(&[(12.0, 3.4), (15.6, 7.0), (12.0, 10.6), (8.4, 7.0)], accent);
            pen.dot((12.0, 7.0), 1.3, fg);
        }
        Icon::SupportFixed => {
            pen.line(&[(10.0, 2.0), (10.0, 11.0)], fg);
            pen.line_w(&[(3.5, 11.0), (16.5, 11.0)], accent, 1.3);
            let mut x = 5.5;
            while x <= 16.6 {
                pen.line_w(&[(x, 11.9), (x - 3.0, 15.5)], muted, 0.8);
                x += 3.0;
            }
        }
        Icon::SupportPinned => {
            pen.line(&[(10.0, 2.0), (10.0, 7.0)], fg);
            pen.closed(&[(10.0, 7.0), (5.5, 13.5), (14.5, 13.5)], accent);
            pen.ground(3.5, 16.5, 13.5, accent, muted);
            pen.dot((10.0, 7.0), 1.5, fg);
        }
        Icon::SupportRoller => {
            pen.line(&[(10.0, 2.0), (10.0, 6.0)], fg);
            pen.closed(&[(10.0, 6.0), (6.0, 11.5), (14.0, 11.5)], accent);
            pen.circle_w((7.6, 13.4), 1.3, accent, 0.8);
            pen.circle_w((12.4, 13.4), 1.3, accent, 0.8);
            pen.ground(3.5, 16.5, 15.3, accent, muted);
            pen.dot((10.0, 6.0), 1.5, fg);
        }
        Icon::SupportFree => {
            pen.line(&[(10.0, 2.0), (10.0, 9.5)], fg);
            pen.circle((10.0, 11.5), 2.0, accent);
            pen.dashed(&[(3.5, 16.5), (16.5, 16.5)], muted);
        }
        Icon::Materials => {
            pen.hatch((3.0, 4.0), (17.0, 16.0), 3.2, accent, 0.8);
            pen.rect((3.0, 4.0), (17.0, 16.0), fg);
        }
        Icon::FrameSections => {
            pen.rect_fill((4.0, 3.0), (16.0, 6.0), accent);
            pen.rect_fill((8.6, 5.5), (11.4, 14.5), accent);
            pen.rect_fill((4.0, 14.0), (16.0, 17.0), accent);
        }
        Icon::ShellSections => {
            let (a, b, c, d) = ((2.0, 10.0), (7.0, 5.0), (18.0, 5.0), (13.0, 10.0));
            let (e, f, g) = ((2.0, 14.5), (13.0, 14.5), (18.0, 9.5));
            pen.fill(&[a, b, c, d], tint);
            pen.fill(&[a, d, f, e], accent);
            pen.fill(&[d, c, g, f], darken(accent, 0.35));
            pen.closed(&[a, b, c, g, f, e], fg);
            pen.line(&[a, d, c], fg);
            pen.line(&[d, f], fg);
        }
        Icon::LoadPatterns => {
            pen.line_w(&[(2.0, 17.0), (18.0, 17.0)], fg, 1.3);
            pen.line(&[(4.0, 3.5), (16.0, 3.5)], accent);
            for x in [4.0, 10.0, 16.0] {
                pen.arrow_sized((x, 3.5), (x, 15.3), 3.6, 2.2, accent);
            }
        }
        Icon::LoadCases => {
            pen.line(&[(6.5, 5.5), (6.5, 2.0), (17.5, 2.0), (17.5, 13.5), (14.0, 13.5)], muted);
            pen.rect((2.5, 5.5), (14.0, 18.0), fg);
            pen.arrow_sized((8.25, 8.0), (8.25, 15.8), 3.6, 2.4, accent);
        }
        Icon::Combinations => {
            pen.line_w(&[(15.0, 5.0), (15.0, 3.0), (5.0, 3.0), (10.5, 10.0), (5.0, 17.0), (15.0, 17.0), (15.0, 15.0)], fg, 1.15);
        }
        Icon::Spectrum => {
            pen.line(&[(3.0, 2.0), (3.0, 17.0), (18.5, 17.0)], fg);
            let mut pts = vec![(3.0, 13.0), (5.5, 6.0), (9.0, 6.0)];
            let mut x = 10.0;
            while x <= 18.01 {
                pts.push((x, 17.0 - 11.0 * 6.0 / (x - 3.0)));
                x += 1.0;
            }
            pen.line(&pts, accent);
        }
        Icon::Diaphragm => {
            let q = [(2.0, 16.0), (6.0, 8.0), (18.0, 8.0), (14.0, 16.0)];
            pen.fill_closed(&q, tint, fg);
            let c = (10.0, 12.0);
            for &k in &q {
                pen.line_w(&[c, k], accent, 0.7);
            }
            for k in q {
                pen.dot(k, 1.3, fg);
            }
            pen.dot(c, 2.1, accent);
        }
        Icon::Divide => {
            pen.line(&[(2.5, 10.0), (17.5, 10.0)], fg);
            pen.dot((2.5, 10.0), 1.8, fg);
            pen.dot((17.5, 10.0), 1.8, fg);
            for x in [7.5, 12.5] {
                pen.line(&[(x, 6.0), (x, 14.0)], accent);
                pen.dot((x, 10.0), 1.6, accent);
            }
        }
        Icon::Replicate => {
            pen.rect_fill((2.0, 12.5), (7.5, 18.0), fg);
            pen.rect((7.25, 7.25), (12.75, 12.75), accent);
            pen.rect((12.5, 2.0), (18.0, 7.5), accent);
        }
        Icon::Move => {
            pen.dashed_rect((2.0, 11.0), (9.0, 18.0), muted);
            pen.rect((11.0, 2.0), (18.0, 9.0), fg);
            pen.arrow((5.5, 14.5), (14.5, 5.5), accent);
        }
        Icon::Mirror => {
            pen.dashed(&[(10.0, 1.5), (10.0, 18.5)], muted);
            pen.fill_closed(&[(8.0, 5.0), (8.0, 15.0), (2.0, 15.0)], fg, fg);
            pen.closed(&[(12.0, 5.0), (12.0, 15.0), (18.0, 15.0)], accent);
        }
        Icon::Extrude => {
            let q = [(2.5, 17.0), (10.0, 17.0), (17.5, 9.5), (10.0, 9.5)];
            pen.fill(&q, tint);
            pen.line_w(&[q[1], q[2], q[3], q[0]], accent, 0.7);
            pen.arrow((10.0, 9.5), (16.0, 3.5), accent);
            pen.line_w(&[q[0], q[1]], fg, 1.2);
            pen.dot(q[0], 1.6, fg);
            pen.dot(q[1], 1.6, fg);
        }
        Icon::Options => {
            let c = (10.0, 10.0);
            for i in 0..8 {
                let a = (i as f32 * 45.0 + 22.5).to_radians();
                let (ca, sa) = (a.cos(), a.sin());
                pen.line_w(&[(c.0 + 5.0 * ca, c.1 + 5.0 * sa), (c.0 + 8.3 * ca, c.1 + 8.3 * sa)], fg, 2.0);
            }
            pen.circle_w(c, 5.2, fg, 1.5);
            pen.circle(c, 2.0, accent);
        }
        Icon::Help => {
            pen.circle((10.0, 10.0), 8.0, fg);
            let mut pts = Pen::arc_pts((10.0, 7.6), 2.8, 180.0, 405.0);
            pts.push((10.0, 11.4));
            pts.push((10.0, 12.6));
            pen.line(&pts, accent);
            pen.dot((10.0, 15.2), 1.2, accent);
        }
        Icon::WindowMaximize => {
            pen.rect_fill((3.0, 4.0), (17.0, 7.0), accent);
            pen.rect((3.0, 4.0), (17.0, 16.0), fg);
        }
        Icon::WindowRestore => {
            pen.line(&[(7.0, 6.0), (7.0, 3.0), (17.0, 3.0), (17.0, 12.0), (14.0, 12.0)], muted);
            pen.rect_fill((3.0, 7.0), (14.0, 9.5), accent);
            pen.rect((3.0, 7.0), (14.0, 17.0), fg);
        }
        Icon::WindowClose => {
            pen.line_w(&[(5.0, 5.0), (15.0, 15.0)], fg, 1.2);
            pen.line_w(&[(15.0, 5.0), (5.0, 15.0)], fg, 1.2);
        }
    }
}

/// A 26×26 toolbar button showing `icon`. `label` is the accessible name
/// (what `get_by_label` finds), `tooltip` the hover text.
pub fn icon_button(ui: &mut Ui, icon: Icon, label: &str, tooltip: &str, selected: bool, enabled: bool) -> Response {
    icon_button_sized(ui, icon, label, tooltip, selected, enabled, 26.0)
}

/// [`icon_button`] with a square of `size` points (the icon is scaled to fit).
pub fn icon_button_sized(ui: &mut Ui, icon: Icon, label: &str, tooltip: &str, selected: bool, enabled: bool, size: f32) -> Response {
    let response = ui.add_enabled(enabled, |ui: &mut Ui| {
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
        if ui.is_rect_visible(rect) {
            let visuals = ui.visuals();
            let painter = ui.painter();
            let radius = CornerRadius::same(3);
            if selected {
                painter.rect_filled(rect, radius, visuals.selection.bg_fill.gamma_multiply(0.55));
                painter.rect_stroke(rect.shrink(0.5), radius, visuals.selection.stroke, StrokeKind::Inside);
            } else if enabled && (response.is_pointer_button_down_on() || response.hovered()) {
                let w = if response.is_pointer_button_down_on() { &visuals.widgets.active } else { &visuals.widgets.hovered };
                painter.rect_filled(rect, radius, w.weak_bg_fill);
            }
            let mut style = IconStyle::from_visuals(visuals);
            if !enabled {
                style = style.disabled();
            }
            let side = (size * 20.0 / 26.0).round();
            paint_icon(painter, Rect::from_center_size(rect.center(), Vec2::splat(side)), icon, &style);
        }
        response.widget_info(|| WidgetInfo::selected(Role::Button, enabled, selected, label));
        response
    });
    let tip = tooltip.to_owned();
    response.on_hover_text(tip.clone()).on_disabled_hover_text(tip)
}
