//! Time functions f(t) for time history analysis: recorded accelerograms,
//! piecewise-linear load histories, sine pulses and ramps.
//!
//! A time function is a dimensionless multiplier. A time history load scales
//! it: a ground acceleration is `f(t) · scale · g`, a pattern load is
//! `pattern · f(t) · scale`.

use crate::ids::Named;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TimeFunctionKind {
    /// Equally spaced samples: `values[k]` is the value at `t = k · dt`. Linear
    /// between samples, zero after the last one.
    Table { dt: f64, values: Vec<f64> },
    /// (time, value) points with strictly increasing times; linear between
    /// points and zero outside them.
    Points { points: Vec<[f64; 2]> },
    /// `amplitude · sin(2π t / period)` for `cycles` cycles, then zero.
    Sine {
        period: f64,
        amplitude: f64,
        cycles: f64,
    },
    /// Rises linearly from zero to `amplitude` over `rise_time`, then stays there.
    Ramp { rise_time: f64, amplitude: f64 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimeFunction {
    pub name: String,
    pub kind: TimeFunctionKind,
}

impl Named for TimeFunction {
    fn name(&self) -> &str {
        &self.name
    }
}

impl TimeFunction {
    pub fn value(&self, t: f64) -> f64 {
        self.kind.value(t)
    }
}

impl TimeFunctionKind {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Table { .. } => "Table",
            Self::Points { .. } => "Points",
            Self::Sine { .. } => "Sine",
            Self::Ramp { .. } => "Ramp",
        }
    }

    pub fn value(&self, t: f64) -> f64 {
        if !(t >= 0.0) {
            return 0.0;
        }
        match self {
            Self::Table { dt, values } => {
                if values.is_empty() || !(*dt > 0.0) {
                    return 0.0;
                }
                let x = t / dt;
                let k = x.floor() as usize;
                if k + 1 < values.len() {
                    let r = x - k as f64;
                    values[k] * (1.0 - r) + values[k + 1] * r
                } else if k + 1 == values.len() && x - k as f64 <= 1e-9 {
                    values[k]
                } else {
                    0.0
                }
            }
            Self::Points { points } => {
                let (Some(first), Some(last)) = (points.first(), points.last()) else {
                    return 0.0;
                };
                if t < first[0] || t > last[0] {
                    return 0.0;
                }
                for w in points.windows(2) {
                    let ([t0, v0], [t1, v1]) = (w[0], w[1]);
                    if t <= t1 {
                        return if t1 > t0 {
                            v0 + (v1 - v0) * (t - t0) / (t1 - t0)
                        } else {
                            v1
                        };
                    }
                }
                last[1]
            }
            &Self::Sine {
                period,
                amplitude,
                cycles,
            } => {
                if !(period > 0.0) || t > period * cycles {
                    return 0.0;
                }
                amplitude * (2.0 * std::f64::consts::PI * t / period).sin()
            }
            &Self::Ramp {
                rise_time,
                amplitude,
            } => {
                if t >= rise_time {
                    amplitude
                } else {
                    amplitude * t / rise_time
                }
            }
        }
    }

    /// Time after which the function no longer changes (zero or constant).
    pub fn duration(&self) -> f64 {
        match self {
            Self::Table { dt, values } => dt * values.len().saturating_sub(1) as f64,
            Self::Points { points } => points.last().map_or(0.0, |p| p[0]),
            Self::Sine { period, cycles, .. } => period * cycles,
            Self::Ramp { rise_time, .. } => *rise_time,
        }
    }

    /// Number of defining samples or points (0 for analytic functions).
    pub fn sample_count(&self) -> usize {
        match self {
            Self::Table { values, .. } => values.len(),
            Self::Points { points } => points.len(),
            _ => 0,
        }
    }

    /// Largest absolute value.
    pub fn peak(&self) -> f64 {
        match self {
            Self::Table { values, .. } => values.iter().fold(0.0, |m, v| m.max(v.abs())),
            Self::Points { points } => points.iter().fold(0.0, |m, p| m.max(p[1].abs())),
            Self::Sine { amplitude, .. } | Self::Ramp { amplitude, .. } => amplitude.abs(),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Table { dt, values } => {
                if !(*dt > 0.0) {
                    return Err("the time step must be positive".into());
                }
                if values.is_empty() {
                    return Err("a table needs at least one value".into());
                }
                if values.iter().any(|v| !v.is_finite()) {
                    return Err("values must be finite numbers".into());
                }
            }
            Self::Points { points } => {
                if points.is_empty() {
                    return Err("at least one point is needed".into());
                }
                if points
                    .iter()
                    .any(|p| !p[0].is_finite() || !p[1].is_finite())
                {
                    return Err("times and values must be finite numbers".into());
                }
                if points[0][0] < 0.0 {
                    return Err("times must not be negative".into());
                }
                if points.windows(2).any(|w| w[1][0] <= w[0][0]) {
                    return Err("times must be strictly increasing".into());
                }
            }
            Self::Sine {
                period,
                amplitude,
                cycles,
            } => {
                if !(*period > 0.0) || !(*cycles > 0.0) {
                    return Err("period and number of cycles must be positive".into());
                }
                if !amplitude.is_finite() {
                    return Err("amplitude must be a finite number".into());
                }
            }
            Self::Ramp {
                rise_time,
                amplitude,
            } => {
                if !(*rise_time > 0.0) {
                    return Err("rise time must be positive".into());
                }
                if !amplitude.is_finite() {
                    return Err("amplitude must be a finite number".into());
                }
            }
        }
        Ok(())
    }
}

/// How the numbers in a text file are arranged.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum SeriesLayout {
    /// Values only, equally spaced at `dt`, read in order. Any number of values
    /// per line is accepted (one column, or several per line as in many
    /// accelerogram formats).
    EqualSpacing { dt: f64 },
    /// One "time, value" pair per line.
    TimeValue,
}

/// Unit of the values of a recorded accelerogram. A time function used as a
/// ground acceleration holds values in g (acceleration = f(t)·scale·g), so a
/// record in another unit is converted on import.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RecordUnit {
    #[default]
    G,
    MetresPerSecondSquared,
    /// cm/s² (gal).
    CentimetresPerSecondSquared,
    MillimetresPerSecondSquared,
}

impl RecordUnit {
    pub const ALL: [RecordUnit; 4] =
        [Self::G, Self::MetresPerSecondSquared, Self::CentimetresPerSecondSquared, Self::MillimetresPerSecondSquared];

    pub fn label(self) -> &'static str {
        match self {
            Self::G => "g",
            Self::MetresPerSecondSquared => "m/s²",
            Self::CentimetresPerSecondSquared => "cm/s² (gal)",
            Self::MillimetresPerSecondSquared => "mm/s²",
        }
    }

    /// Factor from this unit to g (g = 9.80665 m/s²).
    pub fn to_g(self) -> f64 {
        match self {
            Self::G => 1.0,
            Self::MetresPerSecondSquared => 1.0 / crate::GRAVITY,
            Self::CentimetresPerSecondSquared => 0.01 / crate::GRAVITY,
            Self::MillimetresPerSecondSquared => 0.001 / crate::GRAVITY,
        }
    }
}

impl TimeFunctionKind {
    /// The function with every value multiplied by `factor` (times unchanged).
    pub fn scaled(mut self, factor: f64) -> Self {
        match &mut self {
            Self::Table { values, .. } => values.iter_mut().for_each(|v| *v *= factor),
            Self::Points { points } => points.iter_mut().for_each(|p| p[1] *= factor),
            Self::Sine { amplitude, .. } | Self::Ramp { amplitude, .. } => *amplitude *= factor,
        }
        self
    }
}

fn parse_number(token: &str) -> Option<f64> {
    token.parse::<f64>().ok().or_else(|| {
        // Fortran-style exponents: 1.5D-03.
        token.replace(['D', 'd'], "E").parse::<f64>().ok()
    })
}

/// Parses a time series from text (for example an accelerogram file).
///
/// The first `header_lines` lines are skipped. Blank lines and lines starting
/// with `#` or `!` are ignored. Numbers may be separated by spaces, tabs,
/// commas or semicolons.
pub fn parse_time_series(
    text: &str,
    header_lines: usize,
    layout: SeriesLayout,
) -> Result<TimeFunctionKind, String> {
    let mut values = Vec::new();
    let mut points = Vec::new();
    for (n, line) in text.lines().enumerate().skip(header_lines) {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let nums: Vec<f64> = line
            .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
            .filter(|t| !t.is_empty())
            .map(|t| {
                parse_number(t).ok_or_else(|| format!("line {}: '{t}' is not a number", n + 1))
            })
            .collect::<Result<_, _>>()?;
        match layout {
            SeriesLayout::EqualSpacing { .. } => values.extend(nums),
            SeriesLayout::TimeValue => {
                if nums.len() != 2 {
                    return Err(format!(
                        "line {}: expected 'time, value' (found {} numbers)",
                        n + 1,
                        nums.len()
                    ));
                }
                points.push([nums[0], nums[1]]);
            }
        }
    }
    let kind = match layout {
        SeriesLayout::EqualSpacing { dt } => TimeFunctionKind::Table { dt, values },
        SeriesLayout::TimeValue => TimeFunctionKind::Points { points },
    };
    kind.validate()?;
    Ok(kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-12
    }

    #[test]
    fn table_interpolates_and_ends_at_zero() {
        let f = TimeFunctionKind::Table {
            dt: 0.5,
            values: vec![0.0, 1.0, -1.0],
        };
        assert!(close(f.value(0.25), 0.5));
        assert!(close(f.value(0.5), 1.0));
        assert!(close(f.value(0.75), 0.0));
        assert!(close(f.value(1.0), -1.0));
        assert!(close(f.value(1.2), 0.0));
        assert!(close(f.value(-0.1), 0.0));
        assert!(close(f.duration(), 1.0));
    }

    #[test]
    fn points_sine_and_ramp() {
        let p = TimeFunctionKind::Points {
            points: vec![[0.0, 0.0], [1.0, 2.0], [3.0, 2.0]],
        };
        assert!(close(p.value(0.5), 1.0));
        assert!(close(p.value(2.0), 2.0));
        assert!(close(p.value(3.5), 0.0));
        let s = TimeFunctionKind::Sine {
            period: 2.0,
            amplitude: 3.0,
            cycles: 2.0,
        };
        assert!(close(s.value(0.5), 3.0));
        assert!(close(s.value(4.5), 0.0));
        let r = TimeFunctionKind::Ramp {
            rise_time: 2.0,
            amplitude: 4.0,
        };
        assert!(close(r.value(1.0), 2.0));
        assert!(close(r.value(10.0), 4.0));
        assert!(
            TimeFunctionKind::Points {
                points: vec![[1.0, 0.0], [0.5, 1.0]]
            }
            .validate()
            .is_err()
        );
        assert!(
            TimeFunctionKind::Sine {
                period: 0.0,
                amplitude: 1.0,
                cycles: 1.0
            }
            .validate()
            .is_err()
        );
    }

    #[test]
    fn parses_accelerogram_text() {
        let text = "Synthetic record\nunits: g, dt = 0.01 s\n0.0 0.1 0.2\n0.1D0, -0.05\n\n# end\n";
        let t = parse_time_series(text, 2, SeriesLayout::EqualSpacing { dt: 0.01 }).unwrap();
        assert_eq!(
            t,
            TimeFunctionKind::Table {
                dt: 0.01,
                values: vec![0.0, 0.1, 0.2, 0.1, -0.05]
            }
        );
        let pairs = "t a\n0 0\n0.5 1.0\n1.0 0\n";
        let p = parse_time_series(pairs, 1, SeriesLayout::TimeValue).unwrap();
        assert_eq!(p.sample_count(), 3);
        assert!(parse_time_series(pairs, 0, SeriesLayout::TimeValue).is_err());
        assert!(parse_time_series("0 1 2\n", 0, SeriesLayout::TimeValue).is_err());
    }

    /// A record in cm/s² becomes g on import: 981 cm/s² = 1.0004 g.
    #[test]
    fn record_units_convert_to_g() {
        let k = TimeFunctionKind::Table { dt: 0.01, values: vec![0.0, 98.0665, -196.133] }.scaled(RecordUnit::CentimetresPerSecondSquared.to_g());
        let TimeFunctionKind::Table { values, .. } = k else { panic!() };
        assert!(close(values[1], 0.1) && close(values[2], -0.2));
        assert!(close(9.80665 * RecordUnit::MetresPerSecondSquared.to_g(), 1.0));
        assert!(close(RecordUnit::G.to_g(), 1.0));
    }
}
