//! Colour scales shared by painter contours, the legend and the GPU ramp
//! texture: the classic blue → red ramp and two scales that stay readable
//! for people with colour-vision deficiency (about 1 in 12 men) and in grey
//! print (see `docs/research/results-run-ux.md`).

/// Classic ramp: blue → cyan → green → yellow → red.
const CLASSIC: [[u8; 3]; 5] = [[40, 70, 220], [0, 190, 225], [50, 190, 70], [240, 215, 40], [220, 45, 35]];

/// Viridis (van der Walt and Smith, matplotlib; public domain, CC0), nine
/// evenly spaced samples of matplotlib's map: dark violet → blue → green →
/// yellow, lightness rising evenly, so the order of the colours reads in
/// any vision and in grey.
const VIRIDIS: [[u8; 3]; 9] = [
    [0x44, 0x01, 0x54],
    [0x47, 0x2d, 0x7b],
    [0x3b, 0x52, 0x8b],
    [0x2c, 0x72, 0x8e],
    [0x21, 0x91, 0x8c],
    [0x27, 0xad, 0x81],
    [0x5c, 0xc8, 0x63],
    [0xaa, 0xdc, 0x32],
    [0xfd, 0xe7, 0x25],
];

/// Diverging blue → white → red (Paul Tol's "BuRd", the same nine colours as
/// ColorBrewer's RdBu reversed; free to use): negative values blue, zero
/// near-white, positive values red. Blue and red stay apart for red-green
/// colour-vision deficiency.
const BLUE_RED: [[u8; 3]; 9] = [
    [0x21, 0x66, 0xac],
    [0x43, 0x93, 0xc3],
    [0x92, 0xc5, 0xde],
    [0xd1, 0xe5, 0xf0],
    [0xf7, 0xf7, 0xf7],
    [0xfd, 0xdb, 0xc7],
    [0xf4, 0xa5, 0x82],
    [0xd6, 0x60, 0x4d],
    [0xb2, 0x18, 0x2b],
];

/// The colour scale of result contours (Options › Colours…).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ContourPalette {
    /// Blue → cyan → green → yellow → red: the scale engineers know from
    /// other analysis programs (not safe for red-green colour blindness).
    #[default]
    Classic,
    /// Viridis: dark → light, safe for colour-blind readers and in grey.
    Viridis,
    /// Blue → white → red, centred on zero (signed values such as moments).
    BlueRed,
}

impl ContourPalette {
    pub const ALL: [ContourPalette; 3] = [Self::Classic, Self::Viridis, Self::BlueRed];

    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic (blue to red)",
            Self::Viridis => "Colour-blind safe (violet to yellow)",
            Self::BlueRed => "Colour-blind safe, signed (blue, white, red)",
        }
    }

    /// Name in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Viridis => "viridis",
            Self::BlueRed => "blue_red",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.key() == key)
    }

    /// True for a scale centred on zero: the contour range is made
    /// symmetric (−m … m) when the values have both signs.
    pub fn diverging(self) -> bool {
        self == Self::BlueRed
    }

    /// The range a contour of values in `(lo, hi)` is coloured over: for a
    /// diverging scale and values of both signs `(−m, m)` with m the larger
    /// magnitude, so zero is the neutral middle colour.
    pub fn range(self, (lo, hi): (f64, f64)) -> (f64, f64) {
        if self.diverging() && lo < 0.0 && hi > 0.0 {
            let m = lo.abs().max(hi);
            (-m, m)
        } else {
            (lo, hi)
        }
    }

    fn stops(self) -> &'static [[u8; 3]] {
        match self {
            Self::Classic => &CLASSIC,
            Self::Viridis => &VIRIDIS,
            Self::BlueRed => &BLUE_RED,
        }
    }

    /// sRGB colour at `t ∈ [0, 1]` (clamped).
    pub fn rgb(self, t: f64) -> [u8; 3] {
        interpolate(self.stops(), t)
    }

    /// Texels of a `width × 1` RGBA8 ramp texture, texel centres at `(i + ½) / width`.
    pub fn texels(self, width: usize) -> Vec<u8> {
        (0..width)
            .flat_map(|i| {
                let [r, g, b] = self.rgb((i as f64 + 0.5) / width as f64);
                [r, g, b, 255]
            })
            .collect()
    }
}

/// Linear interpolation between evenly spaced colour stops.
fn interpolate(stops: &[[u8; 3]], t: f64) -> [u8; 3] {
    let n = stops.len() - 1;
    let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
    let x = (t * n as f64) as f32;
    let k = (x.floor() as usize).min(n - 1);
    let f = x - k as f32;
    std::array::from_fn(|i| {
        let (a, b) = (stops[k][i] as f32, stops[k + 1][i] as f32);
        // Truncated, as the classic ramp always was (same colours as before).
        (a + (b - a) * f) as u8
    })
}

/// sRGB colour of the classic ramp at `t ∈ [0, 1]` (blue → cyan → green → yellow → red).
pub fn ramp_rgb(t: f64) -> [u8; 3] {
    ContourPalette::Classic.rgb(t)
}

/// Texels of the classic ramp texture (see [`ContourPalette::texels`]).
pub fn ramp_texels(width: usize) -> Vec<u8> {
    ContourPalette::Classic.texels(width)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ramp_ends_and_texture() {
        assert_eq!(ramp_rgb(0.0), [40, 70, 220]);
        assert_eq!(ramp_rgb(1.0), [220, 45, 35]);
        assert_eq!(ramp_rgb(-3.0), ramp_rgb(0.0));
        assert_eq!(ramp_rgb(f64::NAN), ramp_rgb(0.0));
        let t = ramp_texels(256);
        assert_eq!(t.len(), 1024);
        assert_eq!(&t[..3], &ramp_rgb(0.5 / 256.0));
        assert!(t.chunks(4).all(|p| p[3] == 255));
        for p in ContourPalette::ALL {
            assert_eq!(p.rgb(0.0), p.stops()[0]);
            assert_eq!(p.rgb(1.0), *p.stops().last().unwrap());
            assert_eq!(ContourPalette::from_key(p.key()), Some(p));
        }
        assert_eq!(ContourPalette::BlueRed.rgb(0.5), [0xf7, 0xf7, 0xf7]);
    }

    /// Relative luminance (WCAG) of an sRGB colour.
    fn luminance(c: [u8; 3]) -> f64 {
        let f = |v: u8| {
            let s = v as f64 / 255.0;
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
    }

    /// The sequential scale gets lighter all the way (it reads in grey and
    /// in every kind of colour vision); the diverging one gets lighter to
    /// the middle and darker after it.
    #[test]
    fn colour_blind_scales_are_ordered_by_lightness() {
        let samples = |p: ContourPalette| (0..=40).map(|k| luminance(p.rgb(k as f64 / 40.0))).collect::<Vec<_>>();
        let v = samples(ContourPalette::Viridis);
        assert!(v.windows(2).all(|w| w[1] > w[0]), "{v:?}");
        let d = samples(ContourPalette::BlueRed);
        assert!(d[..=20].windows(2).all(|w| w[1] > w[0]) && d[20..].windows(2).all(|w| w[1] < w[0]), "{d:?}");
    }

    #[test]
    fn diverging_range_is_centred_on_zero() {
        assert_eq!(ContourPalette::BlueRed.range((-2.0, 5.0)), (-5.0, 5.0));
        assert_eq!(ContourPalette::BlueRed.range((1.0, 5.0)), (1.0, 5.0));
        assert_eq!(ContourPalette::Viridis.range((-2.0, 5.0)), (-2.0, 5.0));
    }
}
