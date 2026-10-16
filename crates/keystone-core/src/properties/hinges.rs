//! Named release types (RFEM's "member hinges", SAP2000's frame releases
//! with partial fixity) for both ends of a frame.
//!
//! A [`ReleaseType`] holds [`Releases`] for end i and end j: per component
//! (P, V2, V3, T, M2, M3, local member axes) released or not, and for a
//! released component an optional partial-fixity spring. Assigning a type
//! writes the releases into the frame (what the analysis uses) and tags the
//! frame, as for support types: frames edited by hand afterwards no longer
//! count as the type and are left alone when the type changes.

use crate::ids::{FrameId, Named, ReleaseTypeId};
use crate::model::{Model, ReleaseProblem, Releases};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The common release patterns, offered as quick buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReleasePreset {
    /// M2 and M3 released at both ends: a pin-ended member.
    PinnedBoth,
    /// M2 and M3 released at end i.
    PinnedStart,
    /// M2 and M3 released at end j.
    PinnedEnd,
    /// M2 and M3 at both ends and T at end i: axial force only, stable.
    TrussBar,
    /// M3 released at both ends: pinned for bending about local 3 only.
    MajorPinned,
    /// M2 released at both ends: pinned for bending about local 2 only.
    MinorPinned,
}

impl ReleasePreset {
    pub const ALL: [ReleasePreset; 6] =
        [Self::PinnedBoth, Self::PinnedStart, Self::PinnedEnd, Self::TrussBar, Self::MajorPinned, Self::MinorPinned];

    pub fn name(self) -> &'static str {
        match self {
            Self::PinnedBoth => "Pinned both ends",
            Self::PinnedStart => "Pinned at start (i)",
            Self::PinnedEnd => "Pinned at end (j)",
            Self::TrussBar => "Truss bar",
            Self::MajorPinned => "M3 released both ends",
            Self::MinorPinned => "M2 released both ends",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::PinnedBoth => "Moments M2 and M3 released at both ends (a simply supported beam or a pin-ended column)",
            Self::PinnedStart => "Moments M2 and M3 released at end i only (a beam pinned at its start)",
            Self::PinnedEnd => "Moments M2 and M3 released at end j only (a beam pinned at its end)",
            Self::TrussBar => "M2 and M3 at both ends and torsion T at end i: carries axial force only (braces, truss members)",
            Self::MajorPinned => "Only the major-axis moment M3 released at both ends (pinned in the plane of local 2)",
            Self::MinorPinned => "Only the minor-axis moment M2 released at both ends (pinned in the plane of local 3)",
        }
    }

    pub fn releases(self) -> Releases {
        const M: [bool; 6] = [false, false, false, false, true, true];
        const N: [bool; 6] = [false; 6];
        const M3: [bool; 6] = [false, false, false, false, false, true];
        const M2: [bool; 6] = [false, false, false, false, true, false];
        match self {
            Self::PinnedBoth => Releases::new(M, M),
            Self::PinnedStart => Releases::new(M, N),
            Self::PinnedEnd => Releases::new(N, M),
            Self::TrussBar => Releases::new([false, false, false, true, true, true], M),
            Self::MajorPinned => Releases::new(M3, M3),
            Self::MinorPinned => Releases::new(M2, M2),
        }
    }

    pub fn release_type(self) -> ReleaseType {
        ReleaseType { name: self.name().into(), releases: self.releases() }
    }

    /// The preset with exactly these releases (no partial fixity).
    pub fn matching(r: &Releases) -> Option<Self> {
        let r = r.normalised();
        Self::ALL.into_iter().find(|p| p.releases() == r)
    }
}

/// A named release type (see the module docs).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReleaseType {
    pub name: String,
    pub releases: Releases,
}

impl Named for ReleaseType {
    fn name(&self) -> &str {
        &self.name
    }
}

impl ReleaseType {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("the name must not be empty".into());
        }
        self.releases.validate()
    }

    /// Unstable patterns (see [`Releases::instabilities`]).
    pub fn instabilities(&self) -> Vec<ReleaseProblem> {
        self.releases.instabilities()
    }

    /// The releases, e.g. "i: M2 M3 | j: M2 M3 (k)" ("(k)": partial fixity).
    pub fn summary(&self) -> String {
        releases_summary(&self.releases)
    }
}

/// Short text of releases: "i: M2 M3 | j: M3 (k)"; "none" when nothing is released.
pub fn releases_summary(r: &Releases) -> String {
    let end = |end_j: bool| -> String {
        let (flags, _) = r.end(end_j);
        let parts: Vec<String> = (0..6)
            .filter(|&d| flags[d])
            .map(|d| {
                let l = crate::model::RELEASE_LABELS[d];
                if r.is_partial(end_j, d) { format!("{l} (k)") } else { l.to_string() }
            })
            .collect();
        if parts.is_empty() { "-".into() } else { parts.join(" ") }
    };
    if !r.any() {
        return "none".into();
    }
    format!("i: {} | j: {}", end(false), end(true))
}

impl Model {
    /// The release type frame `f` carries, when its releases still equal the type's.
    pub fn release_type_of(&self, f: FrameId) -> Option<ReleaseTypeId> {
        let frame = self.frames.get(f)?;
        let id = frame.release_type?;
        self.release_types.get(id).filter(|t| t.releases.normalised() == frame.releases.normalised()).map(|_| id)
    }

    /// Gives `frames` the release type `id` (releases and tag).
    pub fn assign_release_type(&mut self, frames: impl IntoIterator<Item = FrameId>, id: ReleaseTypeId) {
        let Some(r) = self.release_types.get(id).map(|t| t.releases.normalised()) else { return };
        for f in frames {
            if let Some(frame) = self.frames.get_mut(f) {
                frame.releases = r;
                frame.release_type = Some(id);
            }
        }
    }

    /// Removes every release of `frames` (fully continuous ends).
    pub fn clear_releases(&mut self, frames: impl IntoIterator<Item = FrameId>) {
        for f in frames {
            if let Some(frame) = self.frames.get_mut(f) {
                frame.releases = Releases::NONE;
                frame.release_type = None;
            }
        }
    }

    /// The type for `preset`: an existing type with the preset's releases
    /// (preferring one with its name), or a new one.
    pub fn preset_release_type(&mut self, preset: ReleasePreset) -> ReleaseTypeId {
        let want = preset.release_type();
        let same: Vec<ReleaseTypeId> =
            self.release_types.iter().filter(|(_, t)| t.releases.normalised() == want.releases).map(|(id, _)| id).collect();
        if let Some(&id) = same.iter().find(|&&id| self.release_types[id].name == want.name).or(same.first()) {
            return id;
        }
        let name = self.release_types.unique_name(preset.name());
        self.release_types.insert(ReleaseType { name, ..want })
    }

    /// Replaces type `id` by `new` and updates the frames that carry it and
    /// still have its old releases. Returns how many frames changed.
    pub fn update_release_type(&mut self, id: ReleaseTypeId, new: ReleaseType) -> usize {
        let Some(old) = self.release_types.get(id).map(|t| t.releases.normalised()) else { return 0 };
        let r = new.releases.normalised();
        let mut n = 0;
        for frame in self.frames.iter_mut().map(|(_, x)| x) {
            if frame.release_type == Some(id) && frame.releases.normalised() == old {
                frame.releases = r;
                n += 1;
            }
        }
        self.release_types[id] = ReleaseType { releases: r, ..new };
        n
    }

    /// Deletes type `id`; its frames keep their releases (untagged). Returns
    /// how many frames carried it.
    pub fn remove_release_type(&mut self, id: ReleaseTypeId) -> usize {
        let mut n = 0;
        for frame in self.frames.iter_mut().map(|(_, x)| x) {
            if frame.release_type == Some(id) {
                frame.release_type = None;
                n += 1;
            }
        }
        self.release_types.remove(id);
        n
    }

    /// Frames per release type (only those whose releases match the type).
    pub fn release_type_usage(&self) -> BTreeMap<ReleaseTypeId, Vec<FrameId>> {
        let mut out: BTreeMap<ReleaseTypeId, Vec<FrameId>> = self.release_types.ids().map(|id| (id, Vec::new())).collect();
        for id in self.frames.ids() {
            if let Some(t) = self.release_type_of(id) {
                out.entry(t).or_default().push(id);
            }
        }
        out
    }

    /// Frames with releases but no (matching) release type.
    pub fn untyped_released_frames(&self) -> Vec<FrameId> {
        self.frames.iter().filter(|(id, f)| f.releases.any() && self.release_type_of(*id).is_none()).map(|(id, _)| id).collect()
    }

    /// Gives every untyped released frame a type: an existing type with its
    /// releases, a preset's type, or a new type "Hinge n". The releases stay
    /// exactly as they are. Returns (types created, frames tagged).
    pub fn types_from_existing_releases(&mut self) -> (usize, usize) {
        let frames = self.untyped_released_frames();
        let before = self.release_types.len();
        for &f in &frames {
            let r = self.frames[f].releases.normalised();
            let existing = self.release_types.iter().find(|(_, t)| t.releases.normalised() == r).map(|(id, _)| id);
            let id = match existing {
                Some(id) => id,
                None => match ReleasePreset::matching(&r) {
                    Some(p) => self.preset_release_type(p),
                    None => {
                        let name = self.release_types.unique_name("Hinge 1");
                        self.release_types.insert(ReleaseType { name, releases: r })
                    }
                },
            };
            self.frames[f].release_type = Some(id);
        }
        (self.release_types.len() - before, frames.len())
    }
}

/// Warnings for the unstable patterns of `releases` (see
/// [`Releases::instabilities`]): `what` names the owner ("Release type
/// 'Truss'", "Frame 12"); the messages name `frames`.
pub fn release_messages(releases: &Releases, what: &str, frames: &[FrameId]) -> Vec<crate::Message> {
    releases
        .instabilities()
        .into_iter()
        .map(|p| {
            crate::Message::warning(format!("{what}: {}", p.text))
                .cause(p.cause)
                .help(p.help)
                .objects(frames.iter().map(|&f| crate::check::ObjectRef::Frame(f)))
                .open(crate::Topic::Releases)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_stable_and_distinct() {
        for p in ReleasePreset::ALL {
            assert!(p.releases().instabilities().is_empty(), "{p:?}");
            assert_eq!(ReleasePreset::matching(&p.releases()), Some(p));
        }
    }

    #[test]
    fn instability_rules() {
        let mut r = Releases::NONE;
        r.i[3] = true;
        r.j[3] = true;
        let p = r.instabilities();
        assert_eq!(p.len(), 1);
        assert!(p[0].text.contains("torsion"));
        // A partial-fixity spring at one end holds it.
        r.spring_j[3] = 1e3;
        assert!(r.instabilities().is_empty());
        // M3 at both ends with V2 at one end.
        let mut r = Releases::new([false, true, false, false, false, true], [false, false, false, false, false, true]);
        assert_eq!(r.instabilities().len(), 1);
        r.i[1] = false;
        assert!(r.instabilities().is_empty());
        // Axial released at both ends.
        assert_eq!(Releases::new([true, false, false, false, false, false], [true, false, false, false, false, false]).instabilities().len(), 1);
    }

    #[test]
    fn summary_marks_partial_fixity() {
        let mut r = ReleasePreset::PinnedEnd.releases();
        r.spring_j[5] = 2e6;
        assert_eq!(releases_summary(&r), "i: - | j: M2 M3 (k)");
        assert_eq!(releases_summary(&Releases::NONE), "none");
    }
}
