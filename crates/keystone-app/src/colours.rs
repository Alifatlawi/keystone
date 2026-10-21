//! Result colours chosen in Options › Colours…: the contour scale and the
//! design ratio / status colours, each in a classic form and a form that
//! stays readable with colour-vision deficiency (research and sources in
//! `docs/research/results-run-ux.md`). The choice is the user's (saved in
//! the per-user settings), not the model's.

pub use keystone_render::colormap::ContourPalette;

/// Colours of design ratios and design status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum RatioScheme {
    /// Blue → cyan, green → yellow, orange, red above 1.0.
    #[default]
    Classic,
    /// Blues up to 0.9, amber 0.9–1.0, dark crimson above 1.0: told apart by
    /// lightness as well as hue, so red-green colour-blind readers see the
    /// failures (Okabe and Ito; Tol).
    ColourBlindSafe,
}

impl RatioScheme {
    pub const ALL: [RatioScheme; 2] = [Self::Classic, Self::ColourBlindSafe];

    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic (blue, green, orange, red)",
            Self::ColourBlindSafe => "Colour-blind safe (blue, amber, crimson)",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::ColourBlindSafe => "colour_blind_safe",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.key() == key)
    }
}

/// The result colours in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ResultColours {
    pub contour: ContourPalette,
    pub ratio: RatioScheme,
}

/// Colour-blind safe ratio and status colours: three blues getting darker
/// up to 0.9 (ColorBrewer "Blues"), Okabe–Ito orange for 0.9–1.0 and a
/// dark red above 1.0 (Tol), checked for the common colour-blind types.
mod safe {
    pub const LOW: [u8; 3] = [0x9e, 0xca, 0xe1];
    pub const MID: [u8; 3] = [0x42, 0x92, 0xc6];
    pub const HIGH: [u8; 3] = [0x08, 0x51, 0x9c];
    pub const NEAR: [u8; 3] = [0xe6, 0x9f, 0x00];
    pub const FAIL: [u8; 3] = [0xcc, 0x33, 0x11];
    /// One colour for every pass in the status view (Okabe–Ito blue).
    pub const PASS: [u8; 3] = [0x00, 0x72, 0xb2];
}

/// Colour of a demand/capacity ratio in `scheme` (a ratio that is not a
/// number counts as a failure). Classic: a gradient (see
/// `design::display::ratio_rgb`); colour-blind safe: five steps 0–0.5,
/// 0.5–0.7, 0.7–0.9, 0.9–1.0 and above 1.0, so each band reads off the legend.
pub fn ratio_rgb(scheme: RatioScheme, r: f64) -> [u8; 3] {
    match scheme {
        RatioScheme::Classic => crate::design::display::ratio_rgb(r),
        RatioScheme::ColourBlindSafe => {
            if !r.is_finite() || r > 1.0 {
                safe::FAIL
            } else if r < 0.5 {
                safe::LOW
            } else if r < 0.7 {
                safe::MID
            } else if r < 0.9 {
                safe::HIGH
            } else {
                safe::NEAR
            }
        }
    }
}

/// The ratio bands of the legend in `scheme`: (from, to, label).
pub fn ratio_bands(scheme: RatioScheme) -> &'static [(f64, f64, &'static str)] {
    match scheme {
        RatioScheme::Classic => &[(0.9, 1.0, "0.90 - 1.00"), (0.5, 0.9 - 1e-9, "0.50 - 0.90"), (0.0, 0.5 - 1e-9, "0.00 - 0.50")],
        RatioScheme::ColourBlindSafe => &[(0.9, 1.0, "0.90 - 1.00"), (0.7, 0.9 - 1e-9, "0.70 - 0.90"), (0.5, 0.7 - 1e-9, "0.50 - 0.70"), (0.0, 0.5 - 1e-9, "0.00 - 0.50")],
    }
}

/// Design status of a member for the status view and the design overview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DesignStatus {
    /// Ratio above 1.0.
    Fail,
    /// Ratio 0.9–1.0: passes, close to the limit.
    NearLimit,
    Pass,
    /// Outside the implemented scope (with a reason).
    NotSupported,
    /// No design results for this member.
    NotDesigned,
}

impl DesignStatus {
    pub const ALL: [DesignStatus; 5] = [Self::Fail, Self::NearLimit, Self::Pass, Self::NotSupported, Self::NotDesigned];

    pub fn label(self) -> &'static str {
        match self {
            Self::Fail => "Fails (ratio > 1.00)",
            Self::NearLimit => "Passes, near the limit (0.90–1.00)",
            Self::Pass => "Passes (≤ 0.90)",
            Self::NotSupported => "Not supported",
            Self::NotDesigned => "Not designed",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Self::Fail => "Fail",
            Self::NearLimit => "Near limit",
            Self::Pass => "Pass",
            Self::NotSupported => "Not supported",
            Self::NotDesigned => "Not designed",
        }
    }

    /// The status of a ratio (`None`: not designed).
    pub fn of_ratio(r: Option<f64>) -> Self {
        match r {
            None => Self::NotDesigned,
            Some(r) if !r.is_finite() || r > 1.0 => Self::Fail,
            Some(r) if r >= 0.9 => Self::NearLimit,
            Some(_) => Self::Pass,
        }
    }
}

pub use crate::design::display::{NOT_DESIGNED, NOT_SUPPORTED};

/// Colour of a design status: the ratio colour of its band in `scheme`.
pub fn status_rgb(scheme: RatioScheme, status: DesignStatus) -> [u8; 3] {
    match status {
        DesignStatus::Fail => ratio_rgb(scheme, f64::INFINITY),
        DesignStatus::NearLimit => ratio_rgb(scheme, 0.95),
        DesignStatus::Pass => match scheme {
            // One colour for every pass: green (classic) or blue.
            RatioScheme::Classic => [60, 185, 85],
            RatioScheme::ColourBlindSafe => safe::PASS,
        },
        DesignStatus::NotSupported => NOT_SUPPORTED,
        DesignStatus::NotDesigned => NOT_DESIGNED,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG relative luminance.
    fn luminance(c: [u8; 3]) -> f64 {
        let f = |v: u8| {
            let s = v as f64 / 255.0;
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
    }

    fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// A deuteranope's view of a colour (Viénot, Brettel and Mollon 1999,
    /// in linear RGB): the red and green channels merge.
    fn deuteranope(c: [u8; 3]) -> [f64; 3] {
        let lin = |v: u8| {
            let s = v as f64 / 255.0;
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        let (r, g, b) = (lin(c[0]), lin(c[1]), lin(c[2]));
        [0.29275 * r + 0.70725 * g, 0.29275 * r + 0.70725 * g, -0.02234 * r + 0.02234 * g + b]
    }

    fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
    }

    #[test]
    fn bands_and_statuses() {
        for s in RatioScheme::ALL {
            assert_eq!(RatioScheme::from_key(s.key()), Some(s));
            assert_eq!(ratio_rgb(s, f64::NAN), ratio_rgb(s, 2.0));
            assert_eq!(status_rgb(s, DesignStatus::Fail), ratio_rgb(s, 1.0001));
        }
        assert_eq!(ratio_rgb(RatioScheme::ColourBlindSafe, 0.0), safe::LOW);
        assert_eq!(ratio_rgb(RatioScheme::ColourBlindSafe, 0.8), safe::HIGH);
        assert_eq!(ratio_rgb(RatioScheme::ColourBlindSafe, 1.0), safe::NEAR);
        // Every band of the legend has its own colour.
        for s in RatioScheme::ALL {
            let mut seen: Vec<[u8; 3]> = ratio_bands(s).iter().map(|b| ratio_rgb(s, b.1)).collect();
            seen.push(ratio_rgb(s, 1.5));
            seen.dedup();
            assert_eq!(seen.len(), ratio_bands(s).len() + 1, "{s:?}");
        }
        assert_eq!(DesignStatus::of_ratio(Some(0.95)), DesignStatus::NearLimit);
        assert_eq!(DesignStatus::of_ratio(Some(1.2)), DesignStatus::Fail);
        assert_eq!(DesignStatus::of_ratio(Some(0.3)), DesignStatus::Pass);
        assert_eq!(DesignStatus::of_ratio(None), DesignStatus::NotDesigned);
    }

    /// The colour-blind safe statuses and ratio bands stay apart for a
    /// deuteranope (the classic red and green do not), and the pass, near
    /// limit and fail colours stand out as lines on the black and the
    /// near-white model background (WCAG asks 3:1 for graphics; orange on
    /// white reaches about 2.2:1, so the floor kept here is 1.8:1 and the
    /// labels carry the ratio as text as well).
    #[test]
    fn colour_blind_safe_statuses_stay_apart() {
        let s = RatioScheme::ColourBlindSafe;
        let shown = [DesignStatus::Fail, DesignStatus::NearLimit, DesignStatus::Pass, DesignStatus::NotDesigned];
        for (i, a) in shown.iter().enumerate() {
            for b in &shown[i + 1..] {
                let d = distance(deuteranope(status_rgb(s, *a)), deuteranope(status_rgb(s, *b)));
                assert!(d > 0.08, "{a:?} vs {b:?}: {d}");
            }
        }
        let bands: Vec<[u8; 3]> = [0.2, 0.6, 0.8, 0.95, 1.5].into_iter().map(|r| ratio_rgb(s, r)).collect();
        for w in bands.windows(2) {
            let d = distance(deuteranope(w[0]), deuteranope(w[1]));
            assert!(d > 0.08, "{:?} vs {:?}: {d}", w[0], w[1]);
        }
        let classic = distance(deuteranope(status_rgb(RatioScheme::Classic, DesignStatus::Fail)), deuteranope(status_rgb(RatioScheme::Classic, DesignStatus::Pass)));
        let safe = distance(deuteranope(status_rgb(s, DesignStatus::Fail)), deuteranope(status_rgb(s, DesignStatus::Pass)));
        assert!(safe > classic, "safe {safe} vs classic {classic}");
        for bg in [[0, 0, 0], [250, 251, 253]] {
            for st in [DesignStatus::Fail, DesignStatus::NearLimit, DesignStatus::Pass] {
                assert!(contrast(status_rgb(s, st), bg) >= 1.8, "{st:?} on {bg:?}: {}", contrast(status_rgb(s, st), bg));
            }
        }
    }
}
