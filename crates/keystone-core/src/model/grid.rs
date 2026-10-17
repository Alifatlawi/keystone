//! Grid lines and grid systems (RFEM 6 "building grids", SAP2000
//! "coordinate/grid systems").
//!
//! The model has one **global grid** ([`GridSystem::x`], `y`, `z`: ordinates
//! in m, ascending) at the model origin, without rotation. Its lines get
//! automatic labels (X: A, B, C…; Y: 1, 2, 3…; Z: Z1, Z2…) unless a
//! [`LineStyle`] gives them another label, hides them or moves their
//! bubble. Further **grid systems** ([`GridSystem::systems`], [`GridDef`])
//! have a name, an origin, a rotation about Z and are Cartesian (X, Y, Z
//! lines) or cylindrical (radii, angles in degrees, Z). A Cartesian system
//! may also be inclined ([`GridDef::tilt`]: after the rotation about Z, turned
//! about its Y′ and then its X″, RFEM's "inclined" grid); its levels are then
//! planes normal to its own Z. Each grid system is also a user coordinate
//! system: drawing coordinates and loads can be entered in it.
//!
//! Files without labels, styles or further systems are written exactly as
//! before (`{"x": [...], "y": [...], "z": [...]}`).
//!
//! Grid line coordinates can be typed as a pattern ([`parse_pattern`]):
//! the first value, then spacings, where `n*s` adds `n` lines `s` apart
//! (RFEM: "4*5000" = four more lines at 5,000).

use serde::{Deserialize, Serialize};

/// Where the label bubble of a grid line is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BubbleEnd {
    /// At the start (the low end: the bottom of an X line in plan, the left
    /// of a Y line; the outer end of a radial line).
    #[default]
    Start,
    /// At the end (top of an X line, right of a Y line, inner end of a radial line).
    End,
    /// At both ends.
    Both,
    /// No bubble (the line is drawn without a label).
    None,
}

impl BubbleEnd {
    pub const ALL: [BubbleEnd; 4] = [BubbleEnd::Start, BubbleEnd::End, BubbleEnd::Both, BubbleEnd::None];

    pub fn label(self) -> &'static str {
        match self {
            BubbleEnd::Start => "Start",
            BubbleEnd::End => "End",
            BubbleEnd::Both => "Both",
            BubbleEnd::None => "None",
        }
    }

    pub fn at_start(self) -> bool {
        matches!(self, BubbleEnd::Start | BubbleEnd::Both)
    }

    pub fn at_end(self) -> bool {
        matches!(self, BubbleEnd::End | BubbleEnd::Both)
    }
}

/// One grid line of a [`GridDef`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GridLine {
    /// Position along the direction: m (X, Y, Z, radius) or degrees (angle
    /// of a cylindrical grid), relative to the system's origin.
    pub ordinate: f64,
    pub label: String,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub visible: bool,
    #[serde(default, skip_serializing_if = "is_start")]
    pub bubble: BubbleEnd,
}

impl GridLine {
    pub fn new(ordinate: f64, label: impl Into<String>) -> Self {
        Self { ordinate, label: label.into(), visible: true, bubble: BubbleEnd::Start }
    }
}

/// Cartesian (X, Y, Z lines) or cylindrical (circles of a radius, radial
/// lines at an angle, Z levels) grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum GridKind {
    #[default]
    Cartesian,
    Cylindrical,
}

impl GridKind {
    pub fn label(self) -> &'static str {
        match self {
            GridKind::Cartesian => "Cartesian",
            GridKind::Cylindrical => "Cylindrical",
        }
    }

    /// Names of the three directions: X, Y, Z or R, T (θ), Z.
    pub fn axis_names(self) -> [&'static str; 3] {
        match self {
            GridKind::Cartesian => ["X", "Y", "Z"],
            GridKind::Cylindrical => ["R", "T", "Z"],
        }
    }

    /// True when the direction's ordinates are angles (degrees).
    pub fn is_angle(self, axis: usize) -> bool {
        self == GridKind::Cylindrical && axis == 1
    }
}

/// A grid system: named, with its origin and rotation about the global Z
/// axis, and three sets of grid lines. Also a user coordinate system.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GridDef {
    pub name: String,
    #[serde(default)]
    pub kind: GridKind,
    /// Origin in global coordinates, m.
    #[serde(default)]
    pub origin: [f64; 3],
    /// Rotation about the global Z axis, degrees, counter-clockwise from global X.
    #[serde(default)]
    pub rotation: f64,
    /// X (radius), Y (angle) and Z lines, ascending.
    #[serde(default)]
    pub lines: [Vec<GridLine>; 3],
    /// Shown in the model windows (snapping follows).
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub visible: bool,
    /// Dimension strings between the lines in plans and elevations.
    #[serde(default, skip_serializing_if = "is_false")]
    pub dimensions: bool,
    /// The storeys the system applies to (ETABS: a grid system's story
    /// range); all storeys when unset. Left out of the file when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storeys: Option<StoreyRange>,
    /// Inclination of a Cartesian system (degrees): after `rotation` about
    /// Z, a turn about the turned Y′ and then about the turned X″ (right-hand
    /// rule each; the order of [`super::CoordSystem::angles`]). Zero for a
    /// level grid; not written then.
    #[serde(default, skip_serializing_if = "is_level")]
    pub tilt: [f64; 2],
}

fn is_level(t: &[f64; 2]) -> bool {
    *t == [0.0, 0.0]
}

/// A range of storeys by name, from `bottom` up to `top` (both included):
/// the grid shows in plans of their floors and in elevations between the
/// bottom of `bottom` and the top of `top`. A name that no longer exists
/// lifts the limit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreyRange {
    pub bottom: String,
    pub top: String,
}

/// Settings of a global grid line that differ from the defaults (label,
/// hidden, bubble), found by direction and ordinate. Lines moved outside
/// the grid window (e.g. Z lines following the storeys) fall back to the
/// automatic label.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LineStyle {
    /// 0 = X, 1 = Y, 2 = Z.
    pub axis: u8,
    /// Ordinate of the line, m.
    pub at: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "is_start")]
    pub bubble: BubbleEnd,
}

/// The model's grid: the global grid lines and further grid systems.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GridSystem {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub z: Vec<f64>,
    /// Labels, hidden lines and bubble ends of global lines that differ
    /// from the defaults. Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub styles: Vec<LineStyle>,
    /// Dimension strings of the global grid. Left out of the file when off.
    #[serde(default, skip_serializing_if = "is_false")]
    pub dimensions: bool,
    /// The global grid is hidden. Left out of the file when shown.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    /// Further grid systems (rotated, offset or cylindrical). Left out of
    /// the file when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub systems: Vec<GridDef>,
    /// The storeys the global grid applies to (all when unset; left out of
    /// the file then).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storeys: Option<StoreyRange>,
    /// Named user coordinate systems (origin and three angles) besides the
    /// grid systems. Left out of the file when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub coordinate_systems: Vec<super::CoordSystem>,
}

fn yes() -> bool {
    true
}
fn is_true(v: &bool) -> bool {
    *v
}
fn is_false(v: &bool) -> bool {
    !*v
}
fn is_start(b: &BubbleEnd) -> bool {
    *b == BubbleEnd::Start
}

/// Name of the global grid system (SAP2000: GLOBAL).
pub const GLOBAL_GRID: &str = "Global";

/// Letters label: 0 → A, 25 → Z, 26 → AA.
pub fn letter_label(k: usize) -> String {
    let mut n = k + 1;
    let mut s = Vec::new();
    while n > 0 {
        let r = (n - 1) % 26;
        s.push(b'A' + r as u8);
        n = (n - 1) / 26;
    }
    s.reverse();
    String::from_utf8(s).unwrap()
}

/// The automatic label of line `k` in direction `axis`: letters for X (and
/// radii), numbers for Y (and angles), Z1, Z2… for Z.
pub fn auto_label(axis: usize, k: usize) -> String {
    match axis {
        0 => letter_label(k),
        1 => (k + 1).to_string(),
        _ => format!("Z{}", k + 1),
    }
}

/// How plain numbers in a grid pattern are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PatternMode {
    /// The first value is the first line, every further number a spacing:
    /// "0, 4*6, 7.5" = 0, 6, 12, 18, 24, 31.5 (SAP2000 "display as spacing").
    #[default]
    Spacing,
    /// Every number is the position of a line, `n*s` adds `n` lines `s`
    /// apart after the previous one: "0, 4*6, 31.5" (RFEM's coordinate list).
    Ordinates,
}

/// Splits a pattern into its items: commas, semicolons or spaces separate
/// them; spaces around `*`, `x`, `×` or `@` are allowed ("4 * 6").
fn pattern_items(text: &str) -> Vec<String> {
    let mut norm = text.replace('×', "*");
    for op in ['x', 'X', '*', '@'] {
        while norm.contains(&format!(" {op}")) || norm.contains(&format!("{op} ")) {
            norm = norm.replace(&format!(" {op}"), &op.to_string()).replace(&format!("{op} "), &op.to_string());
        }
    }
    norm.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|t| !t.is_empty()).map(str::to_string).collect()
}

enum Item {
    Value(f64),
    Repeat(usize, f64),
}

fn parse_item(tok: &str, k: usize) -> Result<Item, String> {
    let number = |t: &str| -> Result<f64, String> {
        match t.parse::<f64>() {
            Ok(v) if v.is_finite() => Ok(v),
            _ => Err(format!("Item {k} ('{tok}'): '{t}' is not a number. Write values such as 7.5, or n*spacing such as 4*6")),
        }
    };
    // '*' and '@' always repeat; 'x' only after a count ("4x6", not "six").
    let split = tok.split_once(['*', '@']).or_else(|| tok.split_once(['x', 'X']).filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())));
    match split {
        Some((n, s)) => {
            let n: usize = n.parse().map_err(|_| format!("Item {k} ('{tok}'): the count before '*' must be a whole number, as in 4*6 (four more lines 6 apart)"))?;
            if n == 0 || n > 10_000 {
                return Err(format!("Item {k} ('{tok}'): the count must be between 1 and 10000"));
            }
            let s = number(s)?;
            if s <= 0.0 {
                return Err(format!("Item {k} ('{tok}'): the spacing must be greater than zero"));
            }
            Ok(Item::Repeat(n, s))
        }
        None => Ok(Item::Value(number(tok)?)),
    }
}

/// Reads a grid line pattern into ordinates (in the units typed).
///
/// - [`PatternMode::Spacing`]: the first number is the first line, every
///   further number is the spacing to the next line, `n*s` adds `n` lines
///   `s` apart: "0, 4*6, 7.5" → 0, 6, 12, 18, 24, 31.5.
/// - [`PatternMode::Ordinates`]: numbers are line positions, which must
///   increase; `n*s` adds `n` lines `s` apart: "0, 4*6, 31.5".
///
/// A pattern starting with `n*s` starts at 0 ("3*6" → 0, 6, 12, 18). An
/// empty pattern gives no lines.
pub fn parse_pattern(text: &str, mode: PatternMode) -> Result<Vec<f64>, String> {
    let mut out: Vec<f64> = Vec::new();
    for (i, tok) in pattern_items(text).iter().enumerate() {
        let k = i + 1;
        match parse_item(tok, k)? {
            Item::Repeat(n, s) => {
                let mut last = out.last().copied().unwrap_or_else(|| {
                    out.push(0.0);
                    0.0
                });
                for _ in 0..n {
                    last += s;
                    out.push(last);
                }
            }
            Item::Value(v) => match (mode, out.last().copied()) {
                (_, None) => out.push(v),
                (PatternMode::Spacing, Some(last)) => {
                    if v <= 0.0 {
                        return Err(format!("Item {k} ('{tok}'): spacings must be greater than zero (after the first value every number is a spacing; switch to Ordinates to type positions)"));
                    }
                    out.push(last + v);
                }
                (PatternMode::Ordinates, Some(last)) => {
                    if v <= last {
                        return Err(format!(
                            "Item {k} ('{tok}'): positions must increase, but {tok} is not beyond the previous line at {} (to type spacings, switch to Spacing)",
                            crate::units::fmt_sig(last, 6)
                        ));
                    }
                    out.push(v);
                }
            },
        }
    }
    Ok(out)
}

/// Reads bay widths from 0 ("3*6, 7.5" → 0, 6, 12, 18, 25.5): every number
/// is a bay, `n*s` is `n` bays of `s`. Used by File › New model.
pub fn parse_bays(text: &str) -> Result<Vec<f64>, String> {
    let mut out = vec![0.0];
    let items = pattern_items(text);
    if items.is_empty() {
        return Err("Enter at least one bay, e.g. 6 or 3*6, 7.5".into());
    }
    for (i, tok) in items.iter().enumerate() {
        let k = i + 1;
        let (n, s) = match parse_item(tok, k)? {
            Item::Repeat(n, s) => (n, s),
            Item::Value(v) if v > 0.0 => (1, v),
            Item::Value(_) => return Err(format!("Item {k} ('{tok}'): a bay must be wider than zero")),
        };
        for _ in 0..n {
            let last = *out.last().unwrap();
            out.push(last + s);
        }
    }
    Ok(out)
}

/// Spacings of ordinates printed with `fmt`, runs of equal printed values merged.
fn runs(spacings: &[f64], fmt: &impl Fn(f64) -> String) -> Vec<(usize, String, f64)> {
    let mut parts: Vec<(usize, String, f64)> = Vec::new();
    for &s in spacings {
        let t = fmt(s);
        match parts.last_mut() {
            Some((n, last, _)) if *last == t => *n += 1,
            _ => parts.push((1, t, s)),
        }
    }
    parts
}

/// Writes ordinates back as a pattern of `mode` ([`parse_pattern`] reads
/// it again): "0, 3*6, 7.5" or "0, 3*6, 25.5". `fmt` prints one value.
pub fn format_pattern(ordinates: &[f64], mode: PatternMode, fmt: impl Fn(f64) -> String) -> String {
    let Some(&first) = ordinates.first() else { return String::new() };
    let spacings: Vec<f64> = ordinates.windows(2).map(|w| w[1] - w[0]).collect();
    let mut out = vec![fmt(first)];
    let mut at = 0usize;
    for (n, t, _) in runs(&spacings, &fmt) {
        at += n;
        if n > 1 {
            out.push(format!("{n}*{t}"));
        } else {
            match mode {
                PatternMode::Spacing => out.push(t),
                PatternMode::Ordinates => out.push(fmt(ordinates[at])),
            }
        }
    }
    out.join(", ")
}

/// Bays of ordinates in the form [`parse_bays`] reads ("3*6, 7.5").
pub fn format_bays(ordinates: &[f64], fmt: impl Fn(f64) -> String) -> String {
    let spacings: Vec<f64> = ordinates.windows(2).map(|w| w[1] - w[0]).collect();
    runs(&spacings, &fmt).into_iter().map(|(n, t, _)| if n > 1 { format!("{n}*{t}") } else { t }).collect::<Vec<_>>().join(", ")
}

/// Moved lines of a grid system per direction: (old, new) ordinates.
pub type LineMoves = [Vec<(f64, f64)>; 3];

/// A grid line's drawn shape in global coordinates.
#[derive(Debug, Clone, PartialEq)]
pub enum LineShape {
    Segment([f64; 3], [f64; 3]),
    /// Arc about the vertical axis through `center`, from angle `a0` to `a1`
    /// (radians, global, counter-clockwise; a full circle when `a1 - a0` is 2π).
    Arc { center: [f64; 3], radius: f64, a0: f64, a1: f64 },
}

impl LineShape {
    /// Start and end points.
    pub fn ends(&self) -> ([f64; 3], [f64; 3]) {
        match *self {
            LineShape::Segment(a, b) => (a, b),
            LineShape::Arc { center, radius, a0, a1 } => {
                let p = |t: f64| [center[0] + radius * t.cos(), center[1] + radius * t.sin(), center[2]];
                (p(a0), p(a1))
            }
        }
    }

    /// Points along the shape (`n` segments per full circle for arcs).
    pub fn polyline(&self, n: usize) -> Vec<[f64; 3]> {
        match *self {
            LineShape::Segment(a, b) => vec![a, b],
            LineShape::Arc { center, radius, a0, a1 } => {
                let k = (((a1 - a0).abs() / std::f64::consts::TAU) * n as f64).ceil().max(2.0) as usize;
                (0..=k)
                    .map(|i| {
                        let t = a0 + (a1 - a0) * i as f64 / k as f64;
                        [center[0] + radius * t.cos(), center[1] + radius * t.sin(), center[2]]
                    })
                    .collect()
            }
        }
    }

    pub fn is_full_circle(&self) -> bool {
        matches!(*self, LineShape::Arc { a0, a1, .. } if (a1 - a0) >= std::f64::consts::TAU - 1e-9)
    }
}

/// A drawn grid line: which line, its label and bubble, and its shape.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawnLine {
    pub axis: usize,
    pub index: usize,
    pub label: String,
    pub bubble: BubbleEnd,
    pub shape: LineShape,
}

/// A vertical or horizontal plane through a grid line (for plans and
/// elevations): a point, the unit normal and the in-plane horizontal
/// direction `u` (the second in-plane direction is global Z for vertical
/// planes and `normal × u` for plans; for the planes of an inclined system
/// `normal × u` too: [`GridPlane::v`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridPlane {
    pub point: [f64; 3],
    pub normal: [f64; 3],
    pub u: [f64; 3],
}

impl GridPlane {
    /// The second in-plane direction, `normal × u` (global Z in vertical
    /// planes, the system's Y in plans, its Z in the elevations of an
    /// inclined system).
    pub fn v(&self) -> [f64; 3] {
        let (n, u) = (self.normal, self.u);
        [n[1] * u[2] - n[2] * u[1], n[2] * u[0] - n[0] * u[2], n[0] * u[1] - n[1] * u[0]]
    }

    pub fn distance(&self, p: [f64; 3]) -> f64 {
        (0..3).map(|k| (p[k] - self.point[k]) * self.normal[k]).sum()
    }

    /// The global axis the plane is perpendicular to, if any (within 1e-9).
    pub fn axis_aligned(&self) -> Option<(usize, f64)> {
        (0..3).find(|&k| self.normal[k].abs() > 1.0 - 1e-9).map(|k| (k, self.point[k]))
    }
}

impl GridDef {
    /// A Cartesian system with the given X, Y, Z ordinates and automatic labels.
    pub fn cartesian(name: impl Into<String>, x: &[f64], y: &[f64], z: &[f64]) -> Self {
        let lines = [x, y, z].map(|v| v.iter().enumerate().map(|(k, &o)| GridLine::new(o, auto_label(0, k))).collect::<Vec<_>>());
        let mut d = Self { name: name.into(), kind: GridKind::Cartesian, origin: [0.0; 3], rotation: 0.0, lines, visible: true, dimensions: false, storeys: None, tilt: [0.0; 2] };
        d.relabel_all();
        d
    }

    /// A cylindrical system: radii (m), angles (degrees) and Z ordinates (m).
    pub fn cylindrical(name: impl Into<String>, radii: &[f64], angles: &[f64], z: &[f64]) -> Self {
        let mut d = Self::cartesian(name, radii, angles, z);
        d.kind = GridKind::Cylindrical;
        d
    }

    /// Sets automatic labels on every line.
    pub fn relabel_all(&mut self) {
        for (axis, lines) in self.lines.iter_mut().enumerate() {
            for (k, l) in lines.iter_mut().enumerate() {
                l.label = auto_label(axis, k);
            }
        }
    }

    pub fn ordinates(&self, axis: usize) -> Vec<f64> {
        self.lines[axis].iter().map(|l| l.ordinate).collect()
    }

    fn rot(&self) -> (f64, f64) {
        let r = self.rotation.to_radians();
        (r.cos(), r.sin())
    }

    /// True for an inclined system (turned about more than Z).
    pub fn is_inclined(&self) -> bool {
        !is_level(&self.tilt)
    }

    /// The system's axes X, Y, Z (rows) in global coordinates.
    pub fn axes(&self) -> super::Axes3 {
        if self.is_inclined() {
            super::system_rotation([self.rotation, self.tilt[0], self.tilt[1]])
        } else {
            let (c, s) = self.rot();
            [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]]
        }
    }

    /// Global direction of local X (and of the zero angle of a cylindrical grid).
    pub fn x_dir(&self) -> [f64; 3] {
        if self.is_inclined() {
            return self.axes()[0];
        }
        let (c, s) = self.rot();
        [c, s, 0.0]
    }

    /// Global direction of local Y.
    pub fn y_dir(&self) -> [f64; 3] {
        if self.is_inclined() {
            return self.axes()[1];
        }
        let (c, s) = self.rot();
        [-s, c, 0.0]
    }

    /// Global direction of local Z (global Z unless inclined).
    pub fn z_dir(&self) -> [f64; 3] {
        if self.is_inclined() { self.axes()[2] } else { [0.0, 0.0, 1.0] }
    }

    /// Global point of local Cartesian coordinates (x, y, z) of this system
    /// (also for cylindrical systems: their Cartesian axes).
    pub fn cartesian_to_global(&self, l: [f64; 3]) -> [f64; 3] {
        if self.is_inclined() {
            return self.user_axes().point_to_global(l);
        }
        let (c, s) = self.rot();
        [self.origin[0] + c * l[0] - s * l[1], self.origin[1] + s * l[0] + c * l[1], self.origin[2] + l[2]]
    }

    /// Local Cartesian coordinates of a global point.
    pub fn global_to_cartesian(&self, p: [f64; 3]) -> [f64; 3] {
        if self.is_inclined() {
            return self.user_axes().point_to_local(p);
        }
        let (c, s) = self.rot();
        let d = [p[0] - self.origin[0], p[1] - self.origin[1], p[2] - self.origin[2]];
        [c * d[0] + s * d[1], -s * d[0] + c * d[1], d[2]]
    }

    /// The system's origin and axes (X, Y, Z of the grid in global
    /// coordinates): the coordinate system loads can be entered in.
    pub fn user_axes(&self) -> super::UserAxes {
        super::UserAxes { origin: self.origin, axes: self.axes() }
    }

    /// Global point of grid coordinates: (x, y, z) or (r, θ in degrees, z).
    pub fn to_global(&self, g: [f64; 3]) -> [f64; 3] {
        match self.kind {
            GridKind::Cartesian => self.cartesian_to_global(g),
            GridKind::Cylindrical => {
                let t = g[1].to_radians();
                self.cartesian_to_global([g[0] * t.cos(), g[0] * t.sin(), g[2]])
            }
        }
    }

    /// Grid coordinates of a global point: (x, y, z) or (r, θ in degrees in
    /// (-180, 180], z).
    pub fn to_grid(&self, p: [f64; 3]) -> [f64; 3] {
        let l = self.global_to_cartesian(p);
        match self.kind {
            GridKind::Cartesian => l,
            GridKind::Cylindrical => [l[0].hypot(l[1]), l[1].atan2(l[0]).to_degrees(), l[2]],
        }
    }

    /// The Z levels the grid's intersections lie on (the origin's level when
    /// the system has no Z lines).
    pub fn levels(&self) -> Vec<f64> {
        let z = self.visible_ordinates(2);
        if z.is_empty() { vec![self.origin[2]] } else { z.iter().map(|v| v + self.origin[2]).collect() }
    }

    fn visible_ordinates(&self, axis: usize) -> Vec<f64> {
        self.lines[axis].iter().filter(|l| l.visible).map(|l| l.ordinate).collect()
    }

    /// Global points of all intersections of visible lines (snapping): a
    /// Cartesian grid's X × Y × Z, a cylindrical grid's radii × angles × Z
    /// (and its centre when a radius is 0). Directions without lines count
    /// as a single line at 0.
    pub fn points(&self) -> Vec<[f64; 3]> {
        let or0 = |v: Vec<f64>| if v.is_empty() { vec![0.0] } else { v };
        let (a, b, c) = (or0(self.visible_ordinates(0)), or0(self.visible_ordinates(1)), or0(self.visible_ordinates(2)));
        let mut out = Vec::with_capacity(a.len() * b.len() * c.len());
        for &z in &c {
            for &u in &a {
                if self.kind == GridKind::Cylindrical && u.abs() < 1e-12 {
                    out.push(self.to_global([0.0, 0.0, z]));
                    continue;
                }
                for &v in &b {
                    out.push(self.to_global([u, v, z]));
                }
            }
        }
        out
    }

    /// Angular range of a cylindrical grid's arcs (degrees): from the first
    /// to the last angle line, or a full circle when the lines go round
    /// (the last spacing closes the circle: 0, 30 … 330).
    fn arc_range(&self) -> (f64, f64) {
        let t = self.visible_ordinates(1);
        match t.len() {
            0 | 1 => (0.0, 360.0),
            n => {
                let (first, last) = (t[0], t[n - 1]);
                let step = last - t[n - 2];
                if last - first + step >= 360.0 - 1e-6 { (first, first + 360.0) } else { (first, last) }
            }
        }
    }

    /// Grid lines of the plan at elevation `z` (global), drawn `ext` beyond
    /// the outermost lines: X and Y lines (radial lines and circles). For an
    /// inclined system see [`GridDef::level_lines`].
    pub fn plan_lines(&self, z: f64, ext: f64) -> Vec<DrawnLine> {
        self.level_lines(z - self.origin[2], ext)
    }

    /// The X and Y lines (radial lines and circles) on the system's level
    /// `zl` (its own Z coordinate: the plane normal to its Z axis), drawn
    /// `ext` beyond the outermost lines.
    pub fn level_lines(&self, zl: f64, ext: f64) -> Vec<DrawnLine> {
        let mut out = Vec::new();
        let span = |v: &[f64]| -> (f64, f64) { if v.is_empty() { (0.0, 0.0) } else { (v[0], v[v.len() - 1]) } };
        match self.kind {
            GridKind::Cartesian => {
                let (x0, x1) = span(&self.visible_ordinates(0));
                let (y0, y1) = span(&self.visible_ordinates(1));
                for (axis, lines) in self.lines.iter().take(2).enumerate() {
                    for (k, l) in lines.iter().enumerate().filter(|(_, l)| l.visible) {
                        let (a, b) = if axis == 0 { ([l.ordinate, y0 - ext, zl], [l.ordinate, y1 + ext, zl]) } else { ([x0 - ext, l.ordinate, zl], [x1 + ext, l.ordinate, zl]) };
                        out.push(DrawnLine { axis, index: k, label: l.label.clone(), bubble: l.bubble, shape: LineShape::Segment(self.cartesian_to_global(a), self.cartesian_to_global(b)) });
                    }
                }
            }
            GridKind::Cylindrical => {
                let radii = self.visible_ordinates(0);
                let (r0, r1) = span(&radii);
                let (t0, t1) = self.arc_range();
                let center = self.cartesian_to_global([0.0, 0.0, zl]);
                let rot = self.rotation;
                for (k, l) in self.lines[0].iter().enumerate().filter(|(_, l)| l.visible && l.ordinate > 1e-12) {
                    let shape = LineShape::Arc { center, radius: l.ordinate, a0: (t0 + rot).to_radians(), a1: (t1 + rot).to_radians() };
                    out.push(DrawnLine { axis: 0, index: k, label: l.label.clone(), bubble: l.bubble, shape });
                }
                // Radial lines from beyond the outermost circle (their start,
                // where the bubble goes by default) to the innermost (or the centre).
                let inner = if radii.len() > 1 { r0 } else { 0.0 };
                for (k, l) in self.lines[1].iter().enumerate().filter(|(_, l)| l.visible) {
                    let t = l.ordinate.to_radians();
                    let p = |r: f64| self.cartesian_to_global([r * t.cos(), r * t.sin(), zl]);
                    out.push(DrawnLine { axis: 1, index: k, label: l.label.clone(), bubble: l.bubble, shape: LineShape::Segment(p(r1 + ext), p(inner)) });
                }
            }
        }
        out
    }

    /// The plane of line `k` in direction `axis`: a plan for Z lines, a
    /// vertical plane for X and Y lines of a Cartesian grid and for the
    /// radial lines of a cylindrical grid; `None` for circles.
    pub fn line_plane(&self, axis: usize, k: usize) -> Option<GridPlane> {
        let l = self.lines.get(axis)?.get(k)?;
        if self.is_inclined() {
            // Planes normal to the system's own axes (Cartesian only).
            return match axis {
                2 => Some(GridPlane { point: self.cartesian_to_global([0.0, 0.0, l.ordinate]), normal: self.z_dir(), u: self.x_dir() }),
                0 => Some(GridPlane { point: self.cartesian_to_global([l.ordinate, 0.0, 0.0]), normal: self.x_dir(), u: self.y_dir() }),
                _ => Some(GridPlane { point: self.cartesian_to_global([0.0, l.ordinate, 0.0]), normal: self.y_dir().map(|c| -c), u: self.x_dir() }),
            };
        }
        match (self.kind, axis) {
            (_, 2) => Some(GridPlane { point: [self.origin[0], self.origin[1], self.origin[2] + l.ordinate], normal: [0.0, 0.0, 1.0], u: [1.0, 0.0, 0.0] }),
            (GridKind::Cartesian, 0) => Some(GridPlane { point: self.cartesian_to_global([l.ordinate, 0.0, 0.0]), normal: self.x_dir(), u: self.y_dir() }),
            (GridKind::Cartesian, _) => {
                let y = self.y_dir();
                Some(GridPlane { point: self.cartesian_to_global([0.0, l.ordinate, 0.0]), normal: [-y[0], -y[1], 0.0], u: self.x_dir() })
            }
            (GridKind::Cylindrical, 0) => None,
            (GridKind::Cylindrical, _) => {
                let t = (l.ordinate + self.rotation).to_radians();
                let u = [t.cos(), t.sin(), 0.0];
                Some(GridPlane { point: self.origin, normal: [t.sin(), -t.cos(), 0.0], u })
            }
        }
    }

    /// Checks the lines: finite ordinates, no two lines of a direction at
    /// the same place, no label used twice in a direction, radii not negative.
    pub fn validate(&self) -> Result<(), String> {
        let names = self.kind.axis_names();
        if self.name.trim().is_empty() {
            return Err("A grid system needs a name".into());
        }
        if !self.origin.iter().all(|v| v.is_finite()) || !self.rotation.is_finite() || !self.tilt.iter().all(|v| v.is_finite()) {
            return Err(format!("{}: the origin and rotation must be numbers", self.name));
        }
        if self.is_inclined() && self.kind == GridKind::Cylindrical {
            return Err(format!("{}: a cylindrical grid turns about Z only (an inclined grid is Cartesian)", self.name));
        }
        if self.is_inclined() && self.storeys.is_some() {
            return Err(format!("{}: an inclined grid applies to all storeys (a storey range needs a level grid)", self.name));
        }
        for (axis, lines) in self.lines.iter().enumerate() {
            let mut ords: Vec<(f64, &str)> = lines.iter().map(|l| (l.ordinate, l.label.as_str())).collect();
            if ords.iter().any(|(o, _)| !o.is_finite()) {
                return Err(format!("{}: a {} line has no valid position", self.name, names[axis]));
            }
            if self.kind == GridKind::Cylindrical && axis == 0 && ords.iter().any(|(o, _)| *o < 0.0) {
                return Err(format!("{}: radii must not be negative", self.name));
            }
            ords.sort_by(|a, b| a.0.total_cmp(&b.0));
            for w in ords.windows(2) {
                if (w[1].0 - w[0].0).abs() < 1e-9 {
                    return Err(format!("{}: {} lines {} and {} are at the same position", self.name, names[axis], w[0].1, w[1].1));
                }
            }
            if self.kind.is_angle(axis) {
                if let (Some(a), Some(b)) = (ords.first(), ords.last()) {
                    if b.0 - a.0 >= 360.0 - 1e-9 {
                        return Err(format!("{}: angle lines {} and {} coincide (angles span 360° or more)", self.name, a.1, b.1));
                    }
                }
            }
            let mut labels: Vec<&str> = lines.iter().map(|l| l.label.trim()).collect();
            labels.sort();
            for w in labels.windows(2) {
                if w[0] == w[1] && !w[0].is_empty() {
                    return Err(format!("{}: label {} is used by two {} lines", self.name, w[0], names[axis]));
                }
            }
        }
        Ok(())
    }

    /// Sorts the lines of each direction by ordinate (labels stay with their line).
    pub fn sort(&mut self) {
        for lines in &mut self.lines {
            lines.sort_by(|a, b| a.ordinate.total_cmp(&b.ordinate));
        }
    }

    /// Where a joint at `p` goes when lines move ("glue joints to grid
    /// lines", SAP2000): `moves[axis]` lists (old, new) ordinates of the
    /// moved lines. A coordinate on a moved line (within `tol`, m; along the
    /// arc for angles) takes the line's new ordinate; `None` when the joint
    /// is on no moved line.
    pub fn glued_position(&self, moves: &LineMoves, p: [f64; 3], tol: f64) -> Option<[f64; 3]> {
        let mut g = self.to_grid(p);
        let mut changed = false;
        for axis in 0..3 {
            for &(old, new) in &moves[axis] {
                let on = if self.kind.is_angle(axis) {
                    if g[0] <= tol {
                        false
                    } else {
                        let d = (g[1] - old + 180.0).rem_euclid(360.0) - 180.0;
                        (d.to_radians() * g[0]).abs() <= tol
                    }
                } else {
                    (g[axis] - old).abs() <= tol
                };
                if on {
                    g[axis] = new;
                    changed = true;
                    break;
                }
            }
        }
        changed.then(|| self.to_global(g))
    }
}

impl GridSystem {
    /// A global grid with these ordinates (m) and automatic labels.
    pub fn new(x: Vec<f64>, y: Vec<f64>, z: Vec<f64>) -> Self {
        Self { x, y, z, ..Default::default() }
    }

    pub fn uniform(nx: usize, dx: f64, ny: usize, dy: f64, nz: usize, dz: f64) -> Self {
        let line = |n: usize, d: f64| (0..=n).map(|k| k as f64 * d).collect();
        Self::new(line(nx, dx), line(ny, dy), line(nz, dz))
    }

    /// Label of the x grid line `k` (A, B, ..., Z, AA, ...).
    pub fn x_label(k: usize) -> String {
        letter_label(k)
    }

    fn axis(&self, axis: usize) -> &Vec<f64> {
        match axis {
            0 => &self.x,
            1 => &self.y,
            _ => &self.z,
        }
    }

    fn style(&self, axis: usize, at: f64) -> Option<&LineStyle> {
        self.styles.iter().find(|s| s.axis as usize == axis && (s.at - at).abs() <= 1e-6)
    }

    /// Label of global line `k` in direction `axis` (its own or the automatic one).
    pub fn label(&self, axis: usize, k: usize) -> String {
        let at = self.axis(axis).get(k).copied();
        at.and_then(|at| self.style(axis, at)).and_then(|s| s.label.clone()).unwrap_or_else(|| auto_label(axis, k))
    }

    /// True when global line `k` of `axis` has its own label.
    pub fn has_own_label(&self, axis: usize, k: usize) -> bool {
        self.axis(axis).get(k).and_then(|&at| self.style(axis, at)).is_some_and(|s| s.label.is_some())
    }

    /// The global grid as a grid system ("Global", at the origin, not rotated).
    pub fn global(&self) -> GridDef {
        let lines = [0, 1, 2].map(|axis| {
            self.axis(axis)
                .iter()
                .enumerate()
                .map(|(k, &at)| {
                    let st = self.style(axis, at);
                    GridLine {
                        ordinate: at,
                        label: st.and_then(|s| s.label.clone()).unwrap_or_else(|| auto_label(axis, k)),
                        visible: !st.is_some_and(|s| s.hidden),
                        bubble: st.map_or(BubbleEnd::Start, |s| s.bubble),
                    }
                })
                .collect()
        });
        GridDef {
            name: GLOBAL_GRID.into(),
            kind: GridKind::Cartesian,
            origin: [0.0; 3],
            rotation: 0.0,
            lines,
            visible: !self.hidden,
            dimensions: self.dimensions,
            storeys: self.storeys.clone(),
            tilt: [0.0; 2],
        }
    }

    /// Writes the global grid from a grid system (its origin, rotation and
    /// kind are ignored: the global grid stays at the model origin). Only
    /// settings that differ from the defaults are stored.
    pub fn set_global(&mut self, def: &GridDef) {
        let mut def = def.clone();
        def.sort();
        self.styles.clear();
        for (axis, lines) in def.lines.iter().enumerate() {
            for (k, l) in lines.iter().enumerate() {
                let label = (l.label != auto_label(axis, k)).then(|| l.label.clone());
                if label.is_some() || !l.visible || l.bubble != BubbleEnd::Start {
                    self.styles.push(LineStyle { axis: axis as u8, at: l.ordinate, label, hidden: !l.visible, bubble: l.bubble });
                }
            }
        }
        self.x = def.ordinates(0);
        self.y = def.ordinates(1);
        self.z = def.ordinates(2);
        self.hidden = !def.visible;
        self.dimensions = def.dimensions;
        self.storeys = def.storeys.clone();
    }

    /// All grid systems: the global grid first, then [`GridSystem::systems`].
    pub fn all(&self) -> Vec<GridDef> {
        let mut v = vec![self.global()];
        v.extend(self.systems.iter().cloned());
        v
    }

    /// Grid system `i` of [`GridSystem::all`].
    pub fn get(&self, i: usize) -> Option<GridDef> {
        if i == 0 { Some(self.global()) } else { self.systems.get(i - 1).cloned() }
    }

    /// Replaces all grid systems (the first one is the global grid).
    pub fn set_all(&mut self, defs: &[GridDef]) {
        if let Some(g) = defs.first() {
            self.set_global(g);
        }
        self.systems = defs.iter().skip(1).cloned().map(|mut d| {
            d.sort();
            d
        }).collect();
    }

    /// Global points of the intersections of every visible grid system (snapping).
    pub fn snap_points(&self) -> Vec<[f64; 3]> {
        let mut out = Vec::new();
        for d in self.all().iter().filter(|d| d.visible) {
            out.extend(d.points());
        }
        out
    }

    /// The origin and axes of the grid or coordinate system called `name`
    /// (the global grid's are the global axes); `None` when there is none.
    pub fn user_axes(&self, name: &str) -> Option<super::UserAxes> {
        if name == GLOBAL_GRID {
            return Some(super::UserAxes::GLOBAL);
        }
        self.systems
            .iter()
            .find(|d| d.name == name)
            .map(GridDef::user_axes)
            .or_else(|| self.coordinate_systems.iter().find(|c| c.name == name).map(super::CoordSystem::user_axes))
    }

    /// Names of every system a load can be entered in: Global, the further
    /// grid systems, then the coordinate systems.
    pub fn load_system_names(&self) -> Vec<String> {
        let mut v = self.names();
        v.extend(self.coordinate_systems.iter().map(|c| c.name.clone()));
        v
    }

    /// Checks that grid and coordinate system names are given and unique
    /// (they name the systems loads are entered in).
    pub fn check_system_names(&self) -> Result<(), String> {
        let mut seen: Vec<&str> = vec![GLOBAL_GRID];
        for name in self.systems.iter().map(|d| d.name.as_str()).chain(self.coordinate_systems.iter().map(|c| c.name.as_str())) {
            let n = name.trim();
            if n.is_empty() {
                return Err("Every grid and coordinate system needs a name".into());
            }
            if seen.iter().any(|s| s.eq_ignore_ascii_case(n)) {
                return Err(format!("The name '{n}' is used twice: grid and coordinate systems need different names"));
            }
            seen.push(n);
        }
        Ok(())
    }

    /// The systems the cursor position and typed points can be given in:
    /// Global, the further grid systems, then the coordinate systems.
    pub fn csys_names(&self) -> Vec<String> {
        self.load_system_names()
    }

    /// System `i` of [`GridSystem::csys_names`] as a grid system (a
    /// coordinate system as one without lines).
    pub fn csys(&self, i: usize) -> Option<GridDef> {
        match i.checked_sub(1 + self.systems.len()) {
            Some(k) => self.coordinate_systems.get(k).map(super::CoordSystem::as_grid),
            None => self.get(i),
        }
    }

    /// Names of the grid systems (also user coordinate systems), global first.
    pub fn names(&self) -> Vec<String> {
        std::iter::once(GLOBAL_GRID.to_string()).chain(self.systems.iter().map(|s| s.name.clone())).collect()
    }
}

/// Moves the joints of `model` on the moved lines of grid system `def`
/// (glue to grid lines), then merges joints that now coincide (as Move
/// does); returns how many joints moved.
pub fn glue_joints(model: &mut super::Model, def: &GridDef, moves: &LineMoves) -> usize {
    if moves.iter().all(|m| m.is_empty()) {
        return 0;
    }
    let tol = model.merge_tolerance().max(1e-6);
    let mut n = 0;
    for (_, j) in model.joints.iter_mut() {
        if let Some(p) = def.glued_position(moves, j.position, tol) {
            j.position = p;
            n += 1;
        }
    }
    if n > 0 {
        crate::edit::merge_joints(model, model.merge_tolerance());
    }
    n
}

#[cfg(test)]
#[path = "grid_tests.rs"]
mod tests;
