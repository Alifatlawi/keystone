//! Messages to the user (roadmap U2): what is wrong, which objects, the
//! likely cause and what to do.
//!
//! Every analysis error and warning, model-check finding and design or load
//! generator warning that reaches a person is a [`Message`]:
//! * `text`: what is wrong, naming the objects ("Joint 12 can move freely
//!   in UX: no support, frame, area or constraint holds it in that
//!   direction");
//! * `cause`: the likely causes, when they are not obvious from the text;
//! * `help`: what to do about it;
//! * `objects`: the joints, frames and areas named, so a front end can
//!   select and show them (a "Select" button in the desktop app);
//! * `open`: the definition window that fixes it, when there is one.
//!
//! The analysis messages window, the model check, the model review and the
//! command line all show the same messages. [`Message::full_text`] (also
//! `Display`) gives everything as one paragraph for plain-text output.

pub use crate::check::{ObjectRef, Severity};
use crate::model::Model;
use serde::Serialize;
use std::fmt;

/// The definition window (dialog) that fixes a message's problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub enum Topic {
    Materials,
    FrameSections,
    ShellSections,
    LoadPatterns,
    LoadCases,
    Combinations,
    ResponseSpectra,
    TimeFunctions,
    AnalysisOptions,
    Diaphragms,
    AreaMesh,
    ModelCheck,
    DesignPreferences,
    DesignCombinations,
    FloorLoads,
    SeismicLoads,
    WindLoads,
    Storeys,
    SectionCuts,
    MemberSets,
    Supports,
    Releases,
}

impl Topic {
    /// Where the command lives, for text output ("Define › Load cases…").
    pub fn menu_path(self) -> &'static str {
        match self {
            Self::Materials => "Define › Materials…",
            Self::FrameSections => "Define › Frame sections…",
            Self::ShellSections => "Define › Shell sections…",
            Self::LoadPatterns => "Define › Load patterns…",
            Self::LoadCases => "Define › Load cases…",
            Self::Combinations => "Define › Load combinations…",
            Self::ResponseSpectra => "Define › Response spectrum functions…",
            Self::TimeFunctions => "Define › Time functions…",
            Self::AnalysisOptions => "Analyze › Analysis options…",
            Self::Diaphragms => "Define › Diaphragms…",
            Self::AreaMesh => "Assign › Area mesh…",
            Self::ModelCheck => "Analyze › Check model…",
            Self::DesignPreferences => "Design › Preferences…",
            Self::DesignCombinations => "Design › Select design combinations…",
            Self::FloorLoads => "Define › Floor load areas…",
            Self::SeismicLoads => "Define › Seismic loads…",
            Self::WindLoads => "Define › Wind loads…",
            Self::Storeys => "Define › Storeys…",
            Self::SectionCuts => "Define › Section cuts…",
            Self::MemberSets => "Design › Member sets",
            Self::Supports => "Assign › Supports…",
            Self::Releases => "Assign › Releases…",
        }
    }
}

/// A message to the user: what is wrong, which objects, the likely cause and
/// what to do (see the module docs).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Message {
    #[serde(serialize_with = "severity_name")]
    pub severity: Severity,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cause: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    /// Objects named in the message (ids; not written to result files,
    /// which name them in the text).
    #[serde(skip)]
    pub objects: Vec<ObjectRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<Topic>,
}

fn severity_name<S: serde::Serializer>(s: &Severity, ser: S) -> Result<S::Ok, S::Error> {
    ser.serialize_str(match s {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "info",
    })
}

impl Message {
    pub fn new(severity: Severity, text: impl Into<String>) -> Self {
        Self { severity, text: text.into(), cause: None, help: None, objects: Vec::new(), open: None }
    }

    pub fn error(text: impl Into<String>) -> Self {
        Self::new(Severity::Error, text)
    }

    pub fn warning(text: impl Into<String>) -> Self {
        Self::new(Severity::Warning, text)
    }

    pub fn info(text: impl Into<String>) -> Self {
        Self::new(Severity::Info, text)
    }

    /// The likely cause(s).
    pub fn cause(mut self, cause: impl Into<String>) -> Self {
        self.cause = Some(cause.into());
        self
    }

    /// What to do.
    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    pub fn object(mut self, o: ObjectRef) -> Self {
        if !self.objects.contains(&o) {
            self.objects.push(o);
        }
        self
    }

    pub fn objects(mut self, objects: impl IntoIterator<Item = ObjectRef>) -> Self {
        for o in objects {
            if !self.objects.contains(&o) {
                self.objects.push(o);
            }
        }
        self
    }

    /// The window that fixes the problem.
    pub fn open(mut self, topic: Topic) -> Self {
        self.open = Some(topic);
        self
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    /// Adds the joints, frames and areas the text names (as `joint '12'`,
    /// `frame 'B3'`, `area 'S1'`, or the same with a capital letter) when
    /// the message lists no objects yet.
    pub fn linked(mut self, model: &Model) -> Self {
        if self.objects.is_empty() {
            let mut found = named_objects(model, &self.text);
            if let Some(c) = &self.cause {
                found.extend(named_objects(model, c));
            }
            self = self.objects(found);
        }
        self
    }

    /// Text, cause and help as one paragraph.
    pub fn full_text(&self) -> String {
        let mut s = self.text.clone();
        let mut add = |part: &str| {
            if !(s.ends_with('.') || s.ends_with('?') || s.ends_with('!')) {
                s.push('.');
            }
            s.push(' ');
            s.push_str(part);
        };
        if let Some(c) = &self.cause {
            add(&format!("Likely cause: {c}"));
        }
        if let Some(h) = &self.help {
            add(h);
        }
        if let Some(t) = self.open {
            if self.help.as_ref().is_none_or(|h| !h.contains(t.menu_path())) {
                add(&format!("See {}", t.menu_path()));
            }
        }
        s
    }

    /// Plain-text lines for command-line output: the text after a severity
    /// tag, then indented cause and help lines.
    pub fn lines(&self) -> Vec<String> {
        let tag = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "note",
        };
        let mut out = vec![format!("{tag}: {}", self.text)];
        if let Some(c) = &self.cause {
            out.push(format!("  likely cause: {c}"));
        }
        if let Some(h) = &self.help {
            out.push(format!("  what to do: {h}"));
        }
        if let Some(t) = self.open {
            out.push(format!("  see: {}", t.menu_path()));
        }
        out
    }
}

impl fmt::Display for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.full_text())
    }
}

/// A warning with this text (for code that still builds plain strings; link
/// it to its objects with [`Message::linked`]).
impl From<String> for Message {
    fn from(text: String) -> Self {
        Self::warning(text)
    }
}

impl From<&str> for Message {
    fn from(text: &str) -> Self {
        Self::warning(text)
    }
}

/// Objects a text names as `joint 'A'`, `frame 'B'` or `area 'C'` (also
/// capitalised), in the order they appear, each once. Names of joints the
/// analysis mesh generated ("~3 (mesh of area S1)") give the area.
pub fn named_objects(model: &Model, text: &str) -> Vec<ObjectRef> {
    let mut found: Vec<(usize, ObjectRef)> = Vec::new();
    for (word, kind) in [("joint '", 0), ("frame '", 1), ("area '", 2), ("Joint '", 0), ("Frame '", 1), ("Area '", 2)] {
        let mut start = 0;
        while let Some(k) = text[start..].find(word) {
            let at = start + k;
            let after = &text[at + word.len()..];
            let Some(end) = after.find('\'') else { break };
            let name = &after[..end];
            let o = match kind {
                0 => model.joints.find(name).map(ObjectRef::Joint).or_else(|| mesh_area(model, name)),
                1 => model.frames.find(name).map(ObjectRef::Frame),
                _ => model.areas.find(name).map(ObjectRef::Area),
            };
            if let Some(o) = o {
                found.push((at, o));
            }
            start = at + word.len() + end + 1;
        }
    }
    found.sort_by_key(|f| f.0);
    let mut out = Vec::new();
    for (_, o) in found {
        if !out.contains(&o) {
            out.push(o);
        }
    }
    out
}

/// The area of a generated mesh joint's name "~n (mesh of area A)".
fn mesh_area(model: &Model, name: &str) -> Option<ObjectRef> {
    let rest = name.split("(mesh of area ").nth(1)?;
    model.areas.find(rest.trim_end_matches(')')).map(ObjectRef::Area)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::templates;

    #[test]
    fn full_text_and_lines() {
        let m = Message::error("Joint '3' can move freely in UX")
            .cause("a missing support")
            .help("Add a support at joint '3'.")
            .open(Topic::LoadCases);
        assert_eq!(
            m.full_text(),
            "Joint '3' can move freely in UX. Likely cause: a missing support. Add a support at joint '3'. See Define › Load cases…"
        );
        assert_eq!(m.lines()[0], "error: Joint '3' can move freely in UX");
        assert_eq!(m.lines().len(), 4);
        let json = serde_json::to_value(&m).unwrap();
        assert_eq!(json["severity"], "error");
        assert_eq!(json["open"], "LoadCases");
    }

    #[test]
    fn names_link_to_objects() {
        let model = templates::portal_frame_2d(1, 6.0, 1, 3.0);
        let j = model.joints.first_id().unwrap();
        let f = model.frames.first_id().unwrap();
        let (jn, fname) = (model.joints[j].name.clone(), model.frames[f].name.clone());
        let m = Message::warning(format!("Frame '{fname}' meets joint '{jn}'; joint '{jn}' again; area 'none'")).linked(&model);
        assert_eq!(m.objects, vec![ObjectRef::Frame(f), ObjectRef::Joint(j)]);
        // Objects given explicitly are kept.
        let m = Message::warning(format!("joint '{jn}'")).object(ObjectRef::Frame(f)).linked(&model);
        assert_eq!(m.objects, vec![ObjectRef::Frame(f)]);
    }
}
