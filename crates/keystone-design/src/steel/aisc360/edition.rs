//! The AISC 360 editions the shared implementation in this module computes.
//!
//! AISC 360-16 and AISC 360-22 share almost every member-design clause, so
//! one implementation serves both (decision 0004: editions side by side,
//! sharing code where the clauses are unchanged). The edition travels with
//! the calculation context ([`crate::steel::aisc360::Tr`]) and the few
//! clauses that changed branch on it. The engine of each edition is
//! registered separately: [`crate::steel::aisc360::REGISTRATION`] for
//! 360-16 and [`crate::steel::aisc360_22::REGISTRATION`] for 360-22.
//!
//! What differs in 360-22 for the members Keystone checks (sources: ANSI/AISC
//! 360-22, August 1, 2022, and AISC's "Comparison of ANSI/AISC 360-22 to
//! ANSI/AISC 360-16"; see [`crate::steel::aisc360_22`] for the full list):
//!
//! * Chapter E: the stress of E3/E4/E7 is the nominal stress Fn (360-16:
//!   critical stress Fcr); the equations are unchanged. New E4(d)/(e) for
//!   doubly symmetric I-members with lateral bracing offset from the shear
//!   centre.
//! * F6.2(c): Eq. F6-4 uses 0.70 (360-16: 0.69).
//! * F7.2(b), F7.3(b): F7-2 and F7-6 are interpolations between λp and λr
//!   (360-16: fitted coefficients 3.57/4.0 and 0.305/0.738); F7.3(c) has
//!   no compression-flange local buckling limit state; F7.4 is renumbered
//!   (F7-8 to F7-11).
//! * F11.1: Mp ≤ 1.5FySx for rectangular bars (F11-1) and ≤ 1.6FySx for
//!   rounds (F11-2); F11.2 is renumbered (F11-3 to F11-5).

use crate::common::edition::CodeEdition;
use std::borrow::Cow;

/// An AISC 360 edition implemented by the shared code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Spec {
    /// ANSI/AISC 360-16 (July 7, 2016).
    #[default]
    V16,
    /// ANSI/AISC 360-22 (August 1, 2022).
    V22,
}

impl Spec {
    pub const ALL: [Spec; 2] = [Self::V16, Self::V22];

    /// The edition identifier.
    pub fn edition(self) -> CodeEdition {
        match self {
            Self::V16 => CodeEdition::AISC_360_16,
            Self::V22 => CodeEdition::AISC_360_22,
        }
    }

    /// The implemented AISC 360 edition of `edition`, if any.
    pub fn of(edition: CodeEdition) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.edition() == edition)
    }

    /// "AISC 360-16", "AISC 360-22".
    pub fn label(self) -> &'static str {
        match self {
            Self::V16 => "AISC 360-16",
            Self::V22 => "AISC 360-22",
        }
    }

    pub fn is_22(self) -> bool {
        self == Self::V22
    }

    /// Text of a chapter E calculation in the terms of the edition: 360-22
    /// calls the stress of E3, E4 and E7 the nominal stress Fn where 360-16
    /// has the critical stress Fcr (same equations). Applies to symbols,
    /// formulas, titles and notes; 360-16 text is returned unchanged.
    pub fn ch_e(self, text: &'static str) -> Cow<'static, str> {
        match self {
            Self::V16 => Cow::Borrowed(text),
            Self::V22 => Cow::Owned(chapter_e_terms(text)),
        }
    }

    /// [`Self::ch_e`] for text built at run time.
    pub fn ch_e_owned(self, text: String) -> String {
        match self {
            Self::V16 => text,
            Self::V22 => chapter_e_terms(&text),
        }
    }
}

/// "Fcr" → "Fn" (as a whole symbol, not inside "Fcr,LTB"), "critical stress"
/// → "nominal stress".
fn chapter_e_terms(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(k) = rest.find("Fcr") {
        out.push_str(&rest[..k]);
        let after = &rest[k + 3..];
        // Keep subscripted symbols of other chapters (Fcr,LTB, Fcr,s) as they are.
        if after.starts_with(',') {
            out.push_str("Fcr");
        } else {
            out.push_str("Fn");
        }
        rest = after;
    }
    out.push_str(rest);
    out.replace("Critical stress", "Nominal stress").replace("critical stress", "nominal stress")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editions_and_chapter_e_terms() {
        assert_eq!(Spec::of(CodeEdition::AISC_360_22), Some(Spec::V22));
        assert_eq!(Spec::of(CodeEdition::AISC_360_16), Some(Spec::V16));
        assert_eq!(Spec::of(CodeEdition::ACI_318_19), None);
        assert_eq!(Spec::V16.ch_e("{Fcr}·{Ae}"), "{Fcr}·{Ae}");
        assert_eq!(Spec::V22.ch_e("{Fcr}·{Ae}"), "{Fn}·{Ae}");
        assert_eq!(Spec::V22.ch_e("Critical stress, elastic buckling"), "Nominal stress, elastic buckling");
        assert_eq!(Spec::V22.ch_e("the elastic branch (E3-3) gives Fcr."), "the elastic branch (E3-3) gives Fn.");
        assert_eq!(Spec::V22.ch_e("Fcr,LTB"), "Fcr,LTB");
    }
}
