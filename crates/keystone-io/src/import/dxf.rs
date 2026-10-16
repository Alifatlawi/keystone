//! Reading ASCII DXF drawings: the 2D geometry engineers trace over
//! (architectural plans as background layers).
//!
//! Keystone's own reader for the entity subset a plan needs, not a general
//! DXF library (see `docs/architecture.md`, "DXF"). It reads the `HEADER`
//! (`$INSUNITS`), the `LAYER` table, `BLOCKS` and the model-space
//! `ENTITIES`, and returns flat 2D geometry in drawing units:
//!
//! | DXF entity | read as |
//! |---|---|
//! | `LINE`, `POINT` | line, point |
//! | `LWPOLYLINE`, `POLYLINE`/`VERTEX`/`SEQEND` (2D and 3D polylines) | polyline with bulges (arc segments) |
//! | `CIRCLE`, `ARC` | circle, arc (degrees, counter-clockwise) |
//! | `ELLIPSE`, `SPLINE`, `LEADER` | polyline through points on the curve |
//! | `SOLID`, `TRACE`, `3DFACE` | closed outline |
//! | `TEXT`, `MTEXT`, `ATTRIB` | text (MTEXT formatting removed) |
//! | `INSERT` (also arrays), `DIMENSION` | the block's entities, transformed (nested blocks too) |
//!
//! Everything else (hatches, images, viewports, meshes, paper space …) is
//! counted in the [`DxfReport`] as skipped. Mirrored objects (extrusion
//! direction −Z, common in mirrored blocks) are mirrored back into the
//! plan; Z coordinates are dropped. Binary DXF and DWG files are refused
//! with a message saying how to get an ASCII DXF.
//!
//! Group codes follow the Autodesk DXF Reference (AutoCAD 2012): 8 layer,
//! 62 colour (256 or missing: by layer, 0: by block), 60 = 1 invisible,
//! 67 = 1 paper space, 210/220/230 extrusion; LAYER: 62 < 0 layer off,
//! 70 bit 1 frozen.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::TAU;
use std::path::Path;

/// Why a file could not be read as a drawing.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum DxfError {
    #[error("this is a binary DXF file; Keystone reads ASCII (text) DXF: save the drawing again as ASCII DXF in the CAD program")]
    Binary,
    #[error("this is a DWG drawing ({0}), which Keystone cannot read: export it as ASCII DXF from the CAD program (AutoCAD: Save As › AutoCAD DXF; most CAD programs have a DXF export)")]
    Dwg(String),
    #[error("not a DXF file: {0}")]
    NotDxf(String),
    #[error("{0}")]
    Io(String),
}

/// A drawing layer of the DXF file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DxfLayer {
    pub name: String,
    /// AutoCAD colour index (1–255; 7 is white/black).
    pub color: u8,
    /// Switched off in the drawing (negative colour number).
    #[serde(default, skip_serializing_if = "is_false")]
    pub off: bool,
    /// Frozen in the drawing.
    #[serde(default, skip_serializing_if = "is_false")]
    pub frozen: bool,
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// 2D geometry in drawing units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DxfGeom {
    Point([f64; 2]),
    /// x1, y1, x2, y2.
    Line([f64; 4]),
    /// Vertices as (x, y, bulge of the segment to the next vertex): bulge =
    /// tan(included angle / 4), positive counter-clockwise, 0 straight.
    Polyline { v: Vec<[f64; 3]>, closed: bool },
    /// Centre x, y and radius.
    Circle([f64; 3]),
    /// Centre x, y, radius, start and end angle in degrees (counter-clockwise from start to end).
    Arc([f64; 5]),
    /// `anchor` = horizontal (0 left, 1 centre, 2 right) + 3 × vertical
    /// (0 baseline/bottom, 1 middle, 2 top). `angle` in degrees.
    Text { at: [f64; 2], height: f64, angle: f64, text: String, #[serde(default)] anchor: u8 },
}

/// One drawn object: its layer (index into [`DxfDrawing::layers`]), its own
/// colour (`None`: the layer's) and geometry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DxfEntity {
    pub layer: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u8>,
    pub geom: DxfGeom,
}

/// The geometry of a DXF file, flattened (blocks inserted) and in drawing units.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DxfDrawing {
    /// The `$INSUNITS` header value (0 or missing: unitless; see [`insunits_metres`]).
    #[serde(default)]
    pub insunits: i32,
    pub layers: Vec<DxfLayer>,
    pub entities: Vec<DxfEntity>,
}

/// What was read and what was left out.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DxfReport {
    /// Objects read, by DXF entity type (block contents counted per insert).
    pub read: BTreeMap<String, usize>,
    /// Objects left out, by DXF entity type or reason.
    pub skipped: BTreeMap<String, usize>,
    pub notes: Vec<String>,
}

impl DxfReport {
    /// One-line summary: "1234 objects read (LINE 1000, ARC 234); skipped: HATCH 12".
    pub fn summary(&self) -> String {
        let list = |m: &BTreeMap<String, usize>| m.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ");
        let n: usize = self.read.values().sum();
        let mut s = format!("{n} objects read");
        if !self.read.is_empty() {
            s.push_str(&format!(" ({})", list(&self.read)));
        }
        if !self.skipped.is_empty() {
            s.push_str(&format!("; skipped: {}", list(&self.skipped)));
        }
        s
    }
}

/// A read drawing with its report.
#[derive(Debug, Clone, PartialEq)]
pub struct DxfImport {
    pub drawing: DxfDrawing,
    pub report: DxfReport,
}

/// Metres per drawing unit of an `$INSUNITS` code (`None`: unitless or unknown).
pub fn insunits_metres(code: i32) -> Option<f64> {
    Some(match code {
        1 => 0.0254,
        2 => 0.3048,
        3 => 1609.344,
        4 => 0.001,
        5 => 0.01,
        6 => 1.0,
        7 => 1000.0,
        8 => 0.0254e-6,
        9 => 0.0254e-3,
        10 => 0.9144,
        11 => 1e-10,
        12 => 1e-9,
        13 => 1e-6,
        14 => 0.1,
        15 => 10.0,
        16 => 100.0,
        21 => 1200.0 / 3937.0,
        _ => return None,
    })
}

/// Name of an `$INSUNITS` code.
pub fn insunits_name(code: i32) -> &'static str {
    match code {
        0 => "unitless",
        1 => "inches",
        2 => "feet",
        3 => "miles",
        4 => "millimetres",
        5 => "centimetres",
        6 => "metres",
        7 => "kilometres",
        8 => "microinches",
        9 => "mils",
        10 => "yards",
        11 => "angstroms",
        12 => "nanometres",
        13 => "microns",
        14 => "decimetres",
        15 => "decametres",
        16 => "hectometres",
        21 => "US survey feet",
        _ => "unknown",
    }
}

impl DxfDrawing {
    /// Lowest and highest corner of the geometry (drawing units), text by its insertion point.
    pub fn bounds(&self) -> Option<([f64; 2], [f64; 2])> {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        let mut add = |x: f64, y: f64| {
            lo = [lo[0].min(x), lo[1].min(y)];
            hi = [hi[0].max(x), hi[1].max(y)];
        };
        for e in &self.entities {
            match &e.geom {
                DxfGeom::Point(p) => add(p[0], p[1]),
                DxfGeom::Line(l) => {
                    add(l[0], l[1]);
                    add(l[2], l[3]);
                }
                DxfGeom::Polyline { v, .. } => v.iter().for_each(|p| add(p[0], p[1])),
                DxfGeom::Circle([x, y, r]) | DxfGeom::Arc([x, y, r, _, _]) => {
                    add(x - r, y - r);
                    add(x + r, y + r);
                }
                DxfGeom::Text { at, .. } => add(at[0], at[1]),
            }
        }
        lo[0].is_finite().then_some((lo, hi))
    }

    /// Index of the layer called `name`, if any.
    pub fn layer_index(&self, name: &str) -> Option<usize> {
        self.layers.iter().position(|l| l.name == name)
    }
}

// ---- reading ------------------------------------------------------------------------------

/// Reads a DXF file (see [`parse_dxf_bytes`]).
pub fn read_dxf_file(path: &Path) -> Result<DxfImport, DxfError> {
    let bytes = std::fs::read(path).map_err(|e| DxfError::Io(format!("{}: {e}", path.display())))?;
    parse_dxf_bytes(&bytes)
}

/// Reads DXF file contents: binary DXF and DWG are refused, text that is not
/// UTF-8 is read as Windows-1252/Latin-1 (the code page of older DXF files).
pub fn parse_dxf_bytes(bytes: &[u8]) -> Result<DxfImport, DxfError> {
    if bytes.starts_with(b"AutoCAD Binary DXF") {
        return Err(DxfError::Binary);
    }
    if bytes.len() >= 6 && bytes.starts_with(b"AC1") && bytes[3..6].iter().all(u8::is_ascii_digit) {
        return Err(DxfError::Dwg(dwg_version(&bytes[..6])));
    }
    let text = match std::str::from_utf8(bytes) {
        Ok(t) => std::borrow::Cow::Borrowed(t),
        Err(_) => std::borrow::Cow::Owned(bytes.iter().map(|&b| b as char).collect::<String>()),
    };
    parse_dxf(text.trim_start_matches('\u{feff}'))
}

fn dwg_version(magic: &[u8]) -> String {
    let code = String::from_utf8_lossy(magic).to_string();
    let release = match code.as_str() {
        "AC1015" => "AutoCAD 2000",
        "AC1018" => "AutoCAD 2004",
        "AC1021" => "AutoCAD 2007",
        "AC1024" => "AutoCAD 2010",
        "AC1027" => "AutoCAD 2013",
        "AC1032" => "AutoCAD 2018",
        _ => "",
    };
    if release.is_empty() { code } else { format!("{release} format, {code}") }
}

type Pair<'a> = (i32, &'a str);

fn read_pairs(text: &str) -> Result<Vec<Pair<'_>>, DxfError> {
    let mut lines = text.lines();
    let mut out = Vec::new();
    let mut n = 0usize;
    while let Some(code) = lines.next() {
        n += 1;
        let code = code.trim();
        if code.is_empty() && out.is_empty() {
            continue;
        }
        let Some(value) = lines.next() else {
            if code.is_empty() {
                break;
            }
            return Err(DxfError::NotDxf(format!("line {n}: group code {code} has no value")));
        };
        n += 1;
        let c: i32 = code.parse().map_err(|_| DxfError::NotDxf(format!("line {}: '{}' is not a group code", n - 1, truncate(code))))?;
        out.push((c, value.trim_end_matches('\r')));
    }
    Ok(out)
}

fn truncate(s: &str) -> String {
    s.chars().take(40).collect()
}

/// Parses ASCII DXF text.
pub fn parse_dxf(text: &str) -> Result<DxfImport, DxfError> {
    let pairs = read_pairs(text)?;
    if !pairs.iter().any(|&(c, v)| c == 0 && v.trim() == "SECTION") {
        return Err(DxfError::NotDxf("it has no SECTION; is it a DXF drawing?".into()));
    }
    let mut r = Reader::default();
    let mut i = 0;
    let mut model: Vec<Raw> = Vec::new();
    while i < pairs.len() {
        let (c, v) = pairs[i];
        if c == 0 && v.trim() == "EOF" {
            break;
        }
        if c == 0 && v.trim() == "SECTION" {
            let name = pairs.get(i + 1).filter(|p| p.0 == 2).map(|p| p.1.trim()).unwrap_or("");
            let start = i + 2;
            let end = (start..pairs.len()).find(|&k| pairs[k].0 == 0 && pairs[k].1.trim() == "ENDSEC").unwrap_or(pairs.len());
            let body = &pairs[start.min(end)..end];
            match name {
                "HEADER" => r.header(body),
                "TABLES" => r.tables(body),
                "BLOCKS" => r.blocks(body),
                "ENTITIES" => model = r.entities(&records(body)),
                _ => {}
            }
            i = end + 1;
        } else {
            i += 1;
        }
    }
    let mut out = Out::default();
    for l in &r.layers {
        out.layer(l.clone());
    }
    for raw in &model {
        r.emit(raw, &Xf::IDENTITY, None, None, 0, &mut out);
    }
    if out.capped {
        out.report.notes.push(format!("The drawing was cut off at {MAX_ENTITIES} objects."));
    }
    if r.mirrored_other > 0 {
        out.report.notes.push(format!("{} object(s) drawn in a plane other than XY were projected onto the plan.", r.mirrored_other));
    }
    let mut report = out.report;
    for (k, v) in r.skipped {
        *report.skipped.entry(k).or_default() += v;
    }
    let units = insunits_metres(r.insunits).map_or_else(|| "the file gives no length unit".to_string(), |_| format!("drawing units: {}", insunits_name(r.insunits)));
    report.notes.insert(0, units);
    Ok(DxfImport { drawing: DxfDrawing { insunits: r.insunits, layers: out.layers, entities: out.entities }, report })
}

/// Most objects a drawing may expand to (block arrays can multiply quickly).
pub const MAX_ENTITIES: usize = 2_000_000;
/// Deepest nesting of blocks followed.
const MAX_DEPTH: usize = 16;

/// Splits a section body into records: each starts with a group 0 pair.
fn records<'a>(body: &'a [Pair<'a>]) -> Vec<(&'a str, &'a [Pair<'a>])> {
    let mut out = Vec::new();
    let mut k = 0;
    while k < body.len() {
        if body[k].0 != 0 {
            k += 1;
            continue;
        }
        let end = (k + 1..body.len()).find(|&j| body[j].0 == 0).unwrap_or(body.len());
        out.push((body[k].1.trim(), &body[k + 1..end]));
        k = end;
    }
    out
}

fn num(v: &str) -> f64 {
    v.trim().parse::<f64>().ok().filter(|x| x.is_finite()).unwrap_or(0.0)
}

fn int(v: &str) -> i32 {
    let t = v.trim();
    t.parse::<i32>().or_else(|_| t.parse::<f64>().map(|x| x as i32)).unwrap_or(0)
}

/// Values of a record by group code (the first of each).
struct Groups<'a> {
    pairs: &'a [Pair<'a>],
}

impl<'a> Groups<'a> {
    fn new(pairs: &'a [Pair<'a>]) -> Self {
        Self { pairs }
    }
    fn get(&self, code: i32) -> Option<&'a str> {
        self.pairs.iter().find(|p| p.0 == code).map(|p| p.1)
    }
    fn f(&self, code: i32, default: f64) -> f64 {
        self.get(code).map_or(default, num)
    }
    fn i(&self, code: i32, default: i32) -> i32 {
        self.get(code).map_or(default, int)
    }
    fn s(&self, code: i32) -> String {
        self.get(code).map(|s| s.trim().to_string()).unwrap_or_default()
    }
    fn xy(&self, code: i32) -> [f64; 2] {
        [self.f(code, 0.0), self.f(code + 10, 0.0)]
    }
    /// Extrusion direction is −Z (mirrored), else +Z or another plane.
    fn extrusion(&self) -> Extrusion {
        let (x, y, z) = (self.f(210, 0.0), self.f(220, 0.0), self.f(230, 1.0));
        if x.abs() < 1e-9 && y.abs() < 1e-9 {
            if z < 0.0 { Extrusion::MinusZ } else { Extrusion::PlusZ }
        } else {
            Extrusion::Other
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Extrusion {
    PlusZ,
    MinusZ,
    Other,
}

/// A 2D affine map: x' = m0 x + m1 y + t0, y' = m2 x + m3 y + t1.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Xf {
    m: [f64; 4],
    t: [f64; 2],
}

impl Xf {
    const IDENTITY: Xf = Xf { m: [1.0, 0.0, 0.0, 1.0], t: [0.0, 0.0] };
    const MIRROR_X: Xf = Xf { m: [-1.0, 0.0, 0.0, 1.0], t: [0.0, 0.0] };

    fn apply(&self, p: [f64; 2]) -> [f64; 2] {
        [self.m[0] * p[0] + self.m[1] * p[1] + self.t[0], self.m[2] * p[0] + self.m[3] * p[1] + self.t[1]]
    }
    fn dir(&self, d: [f64; 2]) -> [f64; 2] {
        [self.m[0] * d[0] + self.m[1] * d[1], self.m[2] * d[0] + self.m[3] * d[1]]
    }
    /// self ∘ other (other first).
    fn then_after(&self, other: &Xf) -> Xf {
        let [a, b, c, d] = self.m;
        let [e, f, g, h] = other.m;
        Xf { m: [a * e + b * g, a * f + b * h, c * e + d * g, c * f + d * h], t: self.apply(other.t) }
    }
    fn det(&self) -> f64 {
        self.m[0] * self.m[3] - self.m[1] * self.m[2]
    }
    /// Uniform scale with rotation (and maybe a mirror): circles stay circles.
    fn similar(&self) -> bool {
        let (c1, c2) = ([self.m[0], self.m[2]], [self.m[1], self.m[3]]);
        let (l1, l2) = (c1[0].hypot(c1[1]), c2[0].hypot(c2[1]));
        let dot = c1[0] * c2[0] + c1[1] * c2[1];
        (l1 - l2).abs() <= 1e-9 * l1.max(l2) && dot.abs() <= 1e-9 * l1 * l2
    }
    fn scale(&self) -> f64 {
        self.det().abs().sqrt()
    }
    /// Translate, rotate (degrees), scale, move the base point to the origin.
    fn insert(at: [f64; 2], scale: [f64; 2], rotation: f64, base: [f64; 2]) -> Xf {
        let (s, c) = rotation.to_radians().sin_cos();
        let m = [c * scale[0], -s * scale[1], s * scale[0], c * scale[1]];
        let t0 = Xf { m, t: [0.0, 0.0] }.dir([-base[0], -base[1]]);
        Xf { m, t: [at[0] + t0[0], at[1] + t0[1]] }
    }
}

/// An entity as read, in its own (block or model) coordinates.
#[derive(Debug, Clone)]
struct Raw {
    kind: &'static str,
    layer: String,
    /// Raw colour number (256: by layer, 0: by block).
    color: i32,
    /// Mirror of objects with extrusion −Z.
    ocs: Xf,
    body: RawBody,
}

#[derive(Debug, Clone)]
enum RawBody {
    Geom(DxfGeom),
    Insert { block: String, at: [f64; 2], scale: [f64; 2], rotation: f64, cols: usize, rows: usize, spacing: [f64; 2] },
}

#[derive(Default)]
struct Block {
    base: [f64; 2],
    entities: Vec<Raw>,
}

#[derive(Default)]
struct Reader {
    insunits: i32,
    layers: Vec<DxfLayer>,
    blocks: HashMap<String, Block>,
    skipped: BTreeMap<String, usize>,
    mirrored_other: usize,
}

#[derive(Default)]
struct Out {
    layers: Vec<DxfLayer>,
    index: HashMap<String, u32>,
    entities: Vec<DxfEntity>,
    report: DxfReport,
    capped: bool,
}

impl Out {
    fn layer(&mut self, l: DxfLayer) -> u32 {
        if let Some(&k) = self.index.get(&l.name) {
            return k;
        }
        let k = self.layers.len() as u32;
        self.index.insert(l.name.clone(), k);
        self.layers.push(l);
        k
    }
    fn layer_named(&mut self, name: &str) -> u32 {
        match self.index.get(name) {
            Some(&k) => k,
            None => self.layer(DxfLayer { name: name.to_string(), color: 7, off: false, frozen: false }),
        }
    }
}

impl Reader {
    fn skip(&mut self, what: &str) {
        *self.skipped.entry(what.to_string()).or_default() += 1;
    }

    fn header(&mut self, body: &[Pair]) {
        for (k, p) in body.iter().enumerate() {
            if p.0 == 9 && p.1.trim() == "$INSUNITS" {
                if let Some(v) = body[k + 1..].iter().take_while(|q| q.0 != 9).find(|q| q.0 == 70) {
                    self.insunits = int(v.1);
                }
            }
        }
    }

    fn tables(&mut self, body: &[Pair]) {
        for (kind, g) in records(body) {
            if kind != "LAYER" {
                continue;
            }
            let g = Groups::new(g);
            let name = g.s(2);
            if name.is_empty() {
                continue;
            }
            let color = g.i(62, 7);
            let flags = g.i(70, 0);
            self.layers.push(DxfLayer { name, color: color.unsigned_abs().clamp(1, 255) as u8, off: color < 0, frozen: flags & 1 != 0 });
        }
    }

    fn blocks(&mut self, body: &[Pair]) {
        let recs = records(body);
        let mut k = 0;
        while k < recs.len() {
            if recs[k].0 != "BLOCK" {
                k += 1;
                continue;
            }
            let g = Groups::new(recs[k].1);
            let name = g.s(2);
            let base = g.xy(10);
            let end = (k + 1..recs.len()).find(|&j| recs[j].0 == "ENDBLK").unwrap_or(recs.len());
            let entities = self.entities(&recs[k + 1..end]);
            if !name.is_empty() {
                self.blocks.insert(name, Block { base, entities });
            }
            k = end + 1;
        }
    }

    /// The entities of a list of records (POLYLINE with its VERTEX records, INSERT with its ATTRIBs).
    fn entities(&mut self, recs: &[(&str, &[Pair])]) -> Vec<Raw> {
        let mut out = Vec::new();
        let mut k = 0;
        while k < recs.len() {
            let (kind, pairs) = recs[k];
            k += 1;
            let g = Groups::new(pairs);
            if g.i(67, 0) == 1 {
                self.skip("paper space objects");
                if kind == "POLYLINE" {
                    while k < recs.len() && recs[k].0 != "SEQEND" {
                        k += 1;
                    }
                    k += 1;
                }
                continue;
            }
            let invisible = g.i(60, 0) == 1;
            let ext = g.extrusion();
            if ext == Extrusion::Other && matches!(kind, "CIRCLE" | "ARC" | "LWPOLYLINE" | "INSERT" | "TEXT") {
                self.mirrored_other += 1;
            }
            let ocs = if ext == Extrusion::MinusZ { Xf::MIRROR_X } else { Xf::IDENTITY };
            let raw = |kind: &'static str, body: RawBody| Raw { kind, layer: g.s(8), color: g.i(62, 256), ocs, body };
            let item = match kind {
                "LINE" => Some(raw("LINE", RawBody::Geom(DxfGeom::Line([g.f(10, 0.0), g.f(20, 0.0), g.f(11, 0.0), g.f(21, 0.0)])))),
                "POINT" => Some(raw("POINT", RawBody::Geom(DxfGeom::Point(g.xy(10))))),
                "CIRCLE" => Some(raw("CIRCLE", RawBody::Geom(DxfGeom::Circle([g.f(10, 0.0), g.f(20, 0.0), g.f(40, 0.0)])))),
                "ARC" => Some(raw("ARC", RawBody::Geom(DxfGeom::Arc([g.f(10, 0.0), g.f(20, 0.0), g.f(40, 0.0), g.f(50, 0.0), g.f(51, 360.0)])))),
                "LWPOLYLINE" => {
                    let mut v: Vec<[f64; 3]> = Vec::new();
                    let mut x = None;
                    for &(c, val) in pairs {
                        match c {
                            10 => x = Some(num(val)),
                            20 => {
                                if let Some(x) = x.take() {
                                    v.push([x, num(val), 0.0]);
                                }
                            }
                            42 => {
                                if let Some(last) = v.last_mut() {
                                    last[2] = num(val);
                                }
                            }
                            _ => {}
                        }
                    }
                    Some(raw("LWPOLYLINE", RawBody::Geom(DxfGeom::Polyline { v, closed: g.i(70, 0) & 1 != 0 })))
                }
                "POLYLINE" => {
                    let flags = g.i(70, 0);
                    let mut v = Vec::new();
                    while k < recs.len() && recs[k].0 == "VERTEX" {
                        let vg = Groups::new(recs[k].1);
                        // Polyface face records (flag 128 without 64) carry no point.
                        if vg.i(70, 0) & 128 == 0 || vg.i(70, 0) & 64 != 0 {
                            v.push([vg.f(10, 0.0), vg.f(20, 0.0), vg.f(42, 0.0)]);
                        }
                        k += 1;
                    }
                    if k < recs.len() && recs[k].0 == "SEQEND" {
                        k += 1;
                    }
                    if flags & (16 | 64) != 0 {
                        self.skip("POLYLINE meshes");
                        None
                    } else {
                        Some(raw("POLYLINE", RawBody::Geom(DxfGeom::Polyline { v, closed: flags & 1 != 0 })))
                    }
                }
                "ELLIPSE" => Some(raw("ELLIPSE", RawBody::Geom(ellipse(&g)))),
                "SPLINE" => spline(&g).map(|geom| raw("SPLINE", RawBody::Geom(geom))),
                "LEADER" => {
                    let v = points(pairs, 10).into_iter().map(|p| [p[0], p[1], 0.0]).collect();
                    Some(raw("LEADER", RawBody::Geom(DxfGeom::Polyline { v, closed: false })))
                }
                "SOLID" | "TRACE" | "3DFACE" => {
                    let c = [g.xy(10), g.xy(11), g.xy(12), g.xy(13)];
                    // SOLID and TRACE corners run 1, 2, 4, 3; 3DFACE 1, 2, 3, 4.
                    let order = if kind == "3DFACE" { [0, 1, 2, 3] } else { [0, 1, 3, 2] };
                    let mut v: Vec<[f64; 3]> = order.iter().map(|&j| [c[j][0], c[j][1], 0.0]).collect();
                    v.dedup_by(|a, b| a[0] == b[0] && a[1] == b[1]);
                    let kind = match kind {
                        "SOLID" => "SOLID",
                        "TRACE" => "TRACE",
                        _ => "3DFACE",
                    };
                    Some(raw(kind, RawBody::Geom(DxfGeom::Polyline { v, closed: true })))
                }
                "TEXT" | "ATTRIB" => {
                    let (h, vj) = (g.i(72, 0), g.i(73, 0));
                    let at = if h != 0 || vj != 0 { g.xy(11) } else { g.xy(10) };
                    let anchor = match h {
                        1 | 4 => 1,
                        2 => 2,
                        _ => 0,
                    } + 3 * match (h, vj) {
                        (4, _) | (_, 2) => 1,
                        (_, 3) => 2,
                        _ => 0,
                    };
                    let text = decode_text(&g.s(1));
                    let kind = if kind == "TEXT" { "TEXT" } else { "ATTRIB" };
                    (!text.trim().is_empty())
                        .then(|| raw(kind, RawBody::Geom(DxfGeom::Text { at, height: g.f(40, 0.0), angle: g.f(50, 0.0), text, anchor: anchor as u8 })))
                }
                "MTEXT" => {
                    let mut s = String::new();
                    for &(c, val) in pairs {
                        if c == 3 || c == 1 {
                            s.push_str(val);
                        }
                    }
                    let text = strip_mtext(&s);
                    // Rotation: group 50 in radians, or the X direction vector 11/21.
                    let angle = match g.get(11) {
                        Some(_) => g.f(21, 0.0).atan2(g.f(11, 1.0)).to_degrees(),
                        None => g.f(50, 0.0).to_degrees(),
                    };
                    let a = (g.i(71, 1) - 1).clamp(0, 8);
                    let anchor = (a % 3) + 3 * (2 - a / 3);
                    (!text.trim().is_empty())
                        .then(|| raw("MTEXT", RawBody::Geom(DxfGeom::Text { at: g.xy(10), height: g.f(40, 0.0), angle, text, anchor: anchor as u8 })))
                }
                "INSERT" => {
                    let body = RawBody::Insert {
                        block: g.s(2),
                        at: g.xy(10),
                        scale: [g.f(41, 1.0), g.f(42, 1.0)],
                        rotation: g.f(50, 0.0),
                        cols: g.i(70, 1).clamp(1, 10_000) as usize,
                        rows: g.i(71, 1).clamp(1, 10_000) as usize,
                        spacing: [g.f(44, 0.0), g.f(45, 0.0)],
                    };
                    // Attributes follow the insert (66 = 1) until SEQEND.
                    let item = raw("INSERT", body);
                    if g.i(66, 0) == 1 {
                        while k < recs.len() && recs[k].0 == "ATTRIB" {
                            let ag = Groups::new(recs[k].1);
                            if ag.i(60, 0) != 1 && ag.i(70, 0) & 1 == 0 {
                                let (h, vj) = (ag.i(72, 0), ag.i(74, 0));
                                let at = if h != 0 || vj != 0 { ag.xy(11) } else { ag.xy(10) };
                                let text = decode_text(&ag.s(1));
                                if !text.trim().is_empty() {
                                    out.push(Raw {
                                        kind: "ATTRIB",
                                        layer: ag.s(8),
                                        color: ag.i(62, 256),
                                        ocs: Xf::IDENTITY,
                                        body: RawBody::Geom(DxfGeom::Text { at, height: ag.f(40, 0.0), angle: ag.f(50, 0.0), text, anchor: 0 }),
                                    });
                                }
                            }
                            k += 1;
                        }
                        if k < recs.len() && recs[k].0 == "SEQEND" {
                            k += 1;
                        }
                    }
                    Some(item)
                }
                // A dimension's look is an anonymous block, inserted as is.
                "DIMENSION" => {
                    let block = g.s(2);
                    (!block.is_empty()).then(|| raw("DIMENSION", RawBody::Insert { block, at: [0.0, 0.0], scale: [1.0, 1.0], rotation: 0.0, cols: 1, rows: 1, spacing: [0.0, 0.0] }))
                }
                "SEQEND" | "VERTEX" | "ATTDEF" => None,
                other => {
                    self.skip(other);
                    None
                }
            };
            if let Some(item) = item {
                if invisible {
                    self.skip("invisible objects");
                } else {
                    out.push(item);
                }
            }
        }
        out
    }

    /// Adds `raw` (and, for inserts, the block's entities) to `out` in drawing coordinates.
    fn emit(&self, raw: &Raw, xf: &Xf, parent_layer: Option<&str>, parent_color: Option<u8>, depth: usize, out: &mut Out) {
        if out.entities.len() >= MAX_ENTITIES {
            out.capped = true;
            return;
        }
        // Layer 0 inside a block takes the insert's layer; colour by block takes its colour.
        let layer_name = match (raw.layer.as_str(), parent_layer) {
            ("0", Some(p)) | ("", Some(p)) => p,
            ("", None) => "0",
            (l, _) => l,
        };
        let color = match raw.color {
            0 => parent_color,
            c if (1..=255).contains(&c) => Some(c as u8),
            _ => None,
        };
        let xf = xf.then_after(&raw.ocs);
        match &raw.body {
            RawBody::Geom(geom) => {
                let layer = out.layer_named(layer_name);
                for g in transform(geom, &xf) {
                    out.entities.push(DxfEntity { layer, color, geom: g });
                }
                *out.report.read.entry(raw.kind.to_string()).or_default() += 1;
            }
            RawBody::Insert { block, at, scale, rotation, cols, rows, spacing } => {
                let Some(b) = self.blocks.get(block) else {
                    *out.report.skipped.entry("inserts of missing blocks".into()).or_default() += 1;
                    return;
                };
                if depth >= MAX_DEPTH {
                    *out.report.skipped.entry("blocks nested too deeply".into()).or_default() += 1;
                    return;
                }
                let (s, c) = rotation.to_radians().sin_cos();
                for r in 0..*rows {
                    for k in 0..*cols {
                        let (dx, dy) = (k as f64 * spacing[0], r as f64 * spacing[1]);
                        let at = [at[0] + c * dx - s * dy, at[1] + s * dx + c * dy];
                        let inner = xf.then_after(&Xf::insert(at, *scale, *rotation, b.base));
                        for e in &b.entities {
                            self.emit(e, &inner, Some(layer_name), color, depth + 1, out);
                        }
                    }
                }
                if raw.kind == "INSERT" {
                    *out.report.read.entry("INSERT".into()).or_default() += 1;
                } else {
                    *out.report.read.entry(raw.kind.to_string()).or_default() += 1;
                }
            }
        }
    }
}

/// Every (x, y) of repeated groups `code` / `code + 10`.
fn points(pairs: &[Pair], code: i32) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    let mut x = None;
    for &(c, v) in pairs {
        if c == code {
            x = Some(num(v));
        } else if c == code + 10 {
            if let Some(x) = x.take() {
                out.push([x, num(v)]);
            }
        }
    }
    out
}

fn ellipse(g: &Groups) -> DxfGeom {
    let c = g.xy(10);
    let major = g.xy(11);
    let ratio = g.f(40, 1.0);
    let minor = [-major[1] * ratio, major[0] * ratio];
    let t0 = g.f(41, 0.0);
    let mut t1 = g.f(42, TAU);
    while t1 <= t0 {
        t1 += TAU;
    }
    let full = (t1 - t0 - TAU).abs() < 1e-9;
    let n = (((t1 - t0) / TAU) * 72.0).ceil().max(4.0) as usize;
    let mut v: Vec<[f64; 3]> = (0..=n)
        .map(|k| {
            let t = t0 + (t1 - t0) * k as f64 / n as f64;
            let (s, co) = t.sin_cos();
            [c[0] + co * major[0] + s * minor[0], c[1] + co * major[1] + s * minor[1], 0.0]
        })
        .collect();
    if full {
        v.pop();
    }
    DxfGeom::Polyline { v, closed: full }
}

/// A spline as a polyline through points on the curve (de Boor's algorithm;
/// rational splines with their weights), or through its fit points.
fn spline(g: &Groups) -> Option<DxfGeom> {
    let closed = g.i(70, 0) & 1 != 0;
    let degree = g.i(71, 3).max(1) as usize;
    let knots: Vec<f64> = g.pairs.iter().filter(|p| p.0 == 40).map(|p| num(p.1)).collect();
    let weights: Vec<f64> = g.pairs.iter().filter(|p| p.0 == 41).map(|p| num(p.1)).collect();
    let ctrl = points(g.pairs, 10);
    let fit = points(g.pairs, 11);
    let pts: Vec<[f64; 2]> = if ctrl.len() > degree && knots.len() == ctrl.len() + degree + 1 {
        let w = |k: usize| if weights.len() == ctrl.len() { weights[k] } else { 1.0 };
        let (a, b) = (knots[degree], knots[ctrl.len()]);
        let n = (ctrl.len() * 8).clamp(16, 2000);
        (0..=n).map(|k| de_boor(degree, &knots, &ctrl, &w, a + (b - a) * k as f64 / n as f64)).collect()
    } else if fit.len() >= 2 {
        fit
    } else if ctrl.len() >= 2 {
        ctrl
    } else {
        return None;
    };
    Some(DxfGeom::Polyline { v: pts.into_iter().map(|p| [p[0], p[1], 0.0]).collect(), closed })
}

fn de_boor(p: usize, t: &[f64], c: &[[f64; 2]], w: &impl Fn(usize) -> f64, x: f64) -> [f64; 2] {
    let n = c.len();
    // Knot span k with t[k] <= x < t[k + 1], clamped to the valid range.
    let mut k = p;
    while k + 1 < n && t[k + 1] <= x {
        k += 1;
    }
    let mut d: Vec<[f64; 3]> = (0..=p).map(|j| {
        let i = j + k - p;
        let wi = w(i);
        [c[i][0] * wi, c[i][1] * wi, wi]
    }).collect();
    for r in 1..=p {
        for j in (r..=p).rev() {
            let i = j + k - p;
            let den = t[i + 1 + p - r] - t[i];
            let a = if den.abs() < 1e-300 { 0.0 } else { (x - t[i]) / den };
            for m in 0..3 {
                d[j][m] = (1.0 - a) * d[j - 1][m] + a * d[j][m];
            }
        }
    }
    let q = d[p];
    if q[2].abs() < 1e-300 { [q[0], q[1]] } else { [q[0] / q[2], q[1] / q[2]] }
}

/// Points along a bulged segment from `a` to `b` (both ends included).
pub fn bulge_points(a: [f64; 2], b: [f64; 2], bulge: f64, max_step_deg: f64) -> Vec<[f64; 2]> {
    if bulge.abs() < 1e-12 {
        return vec![a, b];
    }
    let Some((c, r, a0, sweep)) = bulge_arc(a, b, bulge) else { return vec![a, b] };
    let n = ((sweep.abs().to_degrees() / max_step_deg).ceil() as usize).max(2);
    (0..=n)
        .map(|k| {
            let t = a0 + sweep * k as f64 / n as f64;
            if k == 0 {
                a
            } else if k == n {
                b
            } else {
                [c[0] + r * t.cos(), c[1] + r * t.sin()]
            }
        })
        .collect()
}

/// Centre, radius, start angle (radians) and signed sweep of a bulged segment.
pub fn bulge_arc(a: [f64; 2], b: [f64; 2], bulge: f64) -> Option<([f64; 2], f64, f64, f64)> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let chord = dx.hypot(dy);
    if chord < 1e-12 || bulge.abs() < 1e-12 {
        return None;
    }
    let sweep = 4.0 * bulge.atan();
    let r = chord / (2.0 * (sweep / 2.0).sin().abs());
    // Distance from the chord midpoint to the centre, towards the left of a→b for a positive bulge.
    let h = r * (sweep / 2.0).cos().abs() * if bulge.abs() > 1.0 { -1.0 } else { 1.0 };
    let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let left = [-dy / chord, dx / chord];
    let s = bulge.signum();
    let c = [m[0] + left[0] * h * s, m[1] + left[1] * h * s];
    let a0 = (a[1] - c[1]).atan2(a[0] - c[0]);
    Some((c, r, a0, sweep))
}

/// Points along an arc (degrees, counter-clockwise from start to end).
pub fn arc_points(c: [f64; 2], r: f64, start: f64, end: f64, max_step_deg: f64) -> Vec<[f64; 2]> {
    let sweep = arc_sweep(start, end);
    let n = ((sweep / max_step_deg).ceil() as usize).max(2);
    (0..=n)
        .map(|k| {
            let t = (start + sweep * k as f64 / n as f64).to_radians();
            [c[0] + r * t.cos(), c[1] + r * t.sin()]
        })
        .collect()
}

/// Counter-clockwise sweep from `start` to `end` in degrees, in (0, 360].
pub fn arc_sweep(start: f64, end: f64) -> f64 {
    let s = (end - start).rem_euclid(360.0);
    if s < 1e-12 { 360.0 } else { s }
}

/// `geom` mapped by `xf`; circles and arcs under a non-uniform scale become polylines.
fn transform(geom: &DxfGeom, xf: &Xf) -> Vec<DxfGeom> {
    if *xf == Xf::IDENTITY {
        return vec![geom.clone()];
    }
    let p2 = |p: [f64; 2]| xf.apply(p);
    let angle_of = |deg: f64| {
        let d = xf.dir([deg.to_radians().cos(), deg.to_radians().sin()]);
        d[1].atan2(d[0]).to_degrees()
    };
    let mirrored = xf.det() < 0.0;
    match geom {
        DxfGeom::Point(p) => vec![DxfGeom::Point(p2(*p))],
        DxfGeom::Line(l) => {
            let (a, b) = (p2([l[0], l[1]]), p2([l[2], l[3]]));
            vec![DxfGeom::Line([a[0], a[1], b[0], b[1]])]
        }
        DxfGeom::Polyline { v, closed } => {
            if xf.similar() || v.iter().all(|p| p[2] == 0.0) {
                let sign = if mirrored { -1.0 } else { 1.0 };
                let v = v.iter().map(|p| {
                    let q = p2([p[0], p[1]]);
                    [q[0], q[1], p[2] * sign]
                });
                vec![DxfGeom::Polyline { v: v.collect(), closed: *closed }]
            } else {
                // Flatten the arc segments first.
                let n = v.len();
                let segs = if *closed { n } else { n.saturating_sub(1) };
                let mut out: Vec<[f64; 3]> = Vec::new();
                for k in 0..segs {
                    let (a, b) = (v[k], v[(k + 1) % n]);
                    let pts = bulge_points([a[0], a[1]], [b[0], b[1]], a[2], 5.0);
                    let skip = if out.is_empty() { 0 } else { 1 };
                    out.extend(pts.into_iter().skip(skip).map(|p| {
                        let q = p2(p);
                        [q[0], q[1], 0.0]
                    }));
                }
                if segs == 0 {
                    out.extend(v.iter().map(|p| {
                        let q = p2([p[0], p[1]]);
                        [q[0], q[1], 0.0]
                    }));
                }
                if *closed && out.len() > 1 {
                    out.pop();
                }
                vec![DxfGeom::Polyline { v: out, closed: *closed }]
            }
        }
        DxfGeom::Circle([x, y, r]) => {
            if xf.similar() {
                let c = p2([*x, *y]);
                vec![DxfGeom::Circle([c[0], c[1], r * xf.scale()])]
            } else {
                let mut pts = arc_points([*x, *y], *r, 0.0, 360.0, 5.0);
                pts.pop();
                vec![DxfGeom::Polyline { v: pts.into_iter().map(|p| { let q = p2(p); [q[0], q[1], 0.0] }).collect(), closed: true }]
            }
        }
        DxfGeom::Arc([x, y, r, a0, a1]) => {
            if xf.similar() {
                let c = p2([*x, *y]);
                let (s, e) = (angle_of(*a0), angle_of(*a1));
                let (s, e) = if mirrored { (e, s) } else { (s, e) };
                vec![DxfGeom::Arc([c[0], c[1], r * xf.scale(), s.rem_euclid(360.0), e.rem_euclid(360.0)])]
            } else {
                let pts = arc_points([*x, *y], *r, *a0, *a1, 5.0);
                vec![DxfGeom::Polyline { v: pts.into_iter().map(|p| { let q = p2(p); [q[0], q[1], 0.0] }).collect(), closed: false }]
            }
        }
        DxfGeom::Text { at, height, angle, text, anchor } => {
            let up = xf.dir([-(angle.to_radians().sin()), angle.to_radians().cos()]);
            vec![DxfGeom::Text { at: p2(*at), height: height * up[0].hypot(up[1]), angle: angle_of(*angle), text: text.clone(), anchor: *anchor }]
        }
    }
}

// ---- text ------------------------------------------------------------------------------------

/// TEXT control codes (%%c Ø, %%d °, %%p ±, %%% %, %%u/%%o toggles) and \U+XXXX escapes.
fn decode_text(s: &str) -> String {
    let s = unicode_escapes(s);
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '%' && it.peek() == Some(&'%') {
            it.next();
            match it.next().map(|c| c.to_ascii_lowercase()) {
                Some('c') => out.push('Ø'),
                Some('d') => out.push('°'),
                Some('p') => out.push('±'),
                Some('%') => out.push('%'),
                Some('u' | 'o' | 'k') => {}
                Some(d) if d.is_ascii_digit() => {
                    // %%nnn: character number.
                    let mut n = d.to_string();
                    while n.len() < 3 && it.peek().is_some_and(|c| c.is_ascii_digit()) {
                        n.push(it.next().unwrap_or('0'));
                    }
                    if let Some(ch) = n.parse::<u32>().ok().and_then(char::from_u32) {
                        out.push(ch);
                    }
                }
                Some(o) => {
                    out.push_str("%%");
                    out.push(o);
                }
                None => out.push_str("%%"),
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn unicode_escapes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(k) = rest.find("\\U+") {
        out.push_str(&rest[..k]);
        let hex = rest.get(k + 3..k + 7).unwrap_or("");
        match u32::from_str_radix(hex, 16).ok().and_then(char::from_u32).filter(|_| hex.len() == 4) {
            Some(ch) => {
                out.push(ch);
                rest = &rest[k + 7..];
            }
            None => {
                out.push_str("\\U+");
                rest = &rest[k + 3..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// MTEXT without its formatting codes: \P new line, \~ space, \S a^b; stacked
/// as a/b, font/height/colour/width codes and braces dropped.
pub fn strip_mtext(s: &str) -> String {
    let s = decode_text(s);
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '{' | '}' => {}
            '\\' => match it.next() {
                Some('P') | Some('X') => out.push('\n'),
                Some('~') => out.push(' '),
                Some('\\') => out.push('\\'),
                Some('{') => out.push('{'),
                Some('}') => out.push('}'),
                Some('S') => {
                    // Stacked text up to ';': "1^2" or "1/2" or "1#2".
                    for ch in it.by_ref() {
                        match ch {
                            ';' => break,
                            '^' | '#' => out.push('/'),
                            ch => out.push(ch),
                        }
                    }
                }
                Some('L' | 'l' | 'O' | 'o' | 'K' | 'k' | 'N') => {}
                // \f, \F, \H, \C, \c, \W, \Q, \T, \A, \p: up to ';'.
                Some(_) => {
                    for ch in it.by_ref() {
                        if ch == ';' {
                            break;
                        }
                    }
                }
                None => {}
            },
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn bulge_of_a_semicircle() {
        // Bulge 1 from (0,0) to (2,0): a half circle below (clockwise is negative), centre (1,0).
        let (c, r, a0, sweep) = bulge_arc([0.0, 0.0], [2.0, 0.0], 1.0).unwrap();
        assert!((c[0] - 1.0).abs() < 1e-12 && c[1].abs() < 1e-12);
        assert!((r - 1.0).abs() < 1e-12);
        assert!((a0.abs() - PI).abs() < 1e-12 && (sweep - PI).abs() < 1e-12);
        let pts = bulge_points([0.0, 0.0], [2.0, 0.0], 1.0, 10.0);
        // Counter-clockwise from (0,0) through the bottom (1,-1) to (2,0).
        assert!(pts.iter().any(|p| (p[0] - 1.0).abs() < 1e-9 && (p[1] + 1.0).abs() < 1e-9));
        // A quarter circle (bulge tan(22.5°)).
        let b = (PI / 8.0).tan();
        let (c, r, _, sweep) = bulge_arc([1.0, 0.0], [0.0, 1.0], b).unwrap();
        assert!(c[0].abs() < 1e-12 && c[1].abs() < 1e-12 && (r - 1.0).abs() < 1e-12);
        assert!((sweep - PI / 2.0).abs() < 1e-12);
        // A large arc (bulge > 1): 270° from (1,0) to (0,-1) counter-clockwise, centre at the origin.
        let b = (3.0 * PI / 8.0).tan();
        let (c, r, _, _) = bulge_arc([1.0, 0.0], [0.0, -1.0], b).unwrap();
        assert!(c[0].abs() < 1e-9 && c[1].abs() < 1e-9 && (r - 1.0).abs() < 1e-9, "{c:?} {r}");
    }

    #[test]
    fn insert_transform() {
        let xf = Xf::insert([10.0, 5.0], [2.0, 2.0], 90.0, [1.0, 0.0]);
        let p = xf.apply([2.0, 0.0]);
        assert!((p[0] - 10.0).abs() < 1e-12 && (p[1] - 7.0).abs() < 1e-12, "{p:?}");
        assert!(xf.similar());
        assert!(!Xf::insert([0.0, 0.0], [1.0, 2.0], 0.0, [0.0, 0.0]).similar());
        assert!(Xf::MIRROR_X.similar() && Xf::MIRROR_X.det() < 0.0);
    }

    #[test]
    fn mtext_codes() {
        assert_eq!(strip_mtext("{\\fArial|b1;Room}\\P2.40 m"), "Room\n2.40 m");
        assert_eq!(strip_mtext("\\H2.5;\\C1;W\\~1 \\S1^2;"), "W 1 1/2");
        assert_eq!(decode_text("%%c200 %%d %%p5 \\U+00B2"), "Ø200 ° ±5 ²");
    }

    #[test]
    fn spline_through_its_curve() {
        // A clamped quadratic B-spline with 3 control points is a parabola arc
        // from the first to the last control point.
        let text = "0\nSPLINE\n8\nA\n70\n8\n71\n2\n72\n6\n73\n3\n40\n0\n40\n0\n40\n0\n40\n1\n40\n1\n40\n1\n10\n0\n20\n0\n10\n1\n20\n2\n10\n2\n20\n0\n";
        let pairs = read_pairs(text).unwrap();
        let g = Groups::new(&pairs[1..]);
        let DxfGeom::Polyline { v, .. } = spline(&g).unwrap() else { panic!() };
        let (first, last) = (v[0], v[v.len() - 1]);
        assert!(first[0].abs() < 1e-12 && (last[0] - 2.0).abs() < 1e-12 && last[1].abs() < 1e-12);
        // Peak at t = 0.5: (1, 1).
        let mid = v[v.len() / 2];
        assert!((mid[0] - 1.0).abs() < 1e-9 && (mid[1] - 1.0).abs() < 1e-9, "{mid:?}");
    }
}
