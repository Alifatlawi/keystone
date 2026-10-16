//! Combined forces (AISC 360-16 H1) and the lateral-torsional buckling
//! modification factor Cb (F1).

use crate::steel::aisc360::Tr;
use crate::common::trace::{TraceSection, TraceUnit};
use serde::Serialize;

use TraceUnit as U;

/// Result of the H1.1 interaction check.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Interaction {
    /// Pr / Pc.
    pub axial: f64,
    /// Mr33 / Mc33 and Mr22 / Mc22.
    pub flexure_33: f64,
    pub flexure_22: f64,
    /// Interaction value; ≤ 1.0 passes.
    pub ratio: f64,
    /// "H1-1a" or "H1-1b".
    pub equation: &'static str,
}

fn quotient(demand: f64, capacity: f64) -> f64 {
    if demand == 0.0 {
        0.0
    } else if capacity > 0.0 {
        demand / capacity
    } else {
        f64::INFINITY
    }
}

/// H1.1 interaction of axial force and biaxial flexure for doubly and singly
/// symmetric members. Demands are magnitudes; capacities are available
/// strengths (φRn or Rn/Ω). When Pr/Pc reaches 0.2 the axial term enters in
/// full and the flexural terms are scaled by 8/9 (H1-1a); below it, half the
/// axial term is added to the full flexural terms (H1-1b).
pub fn h1_interaction(pr: f64, pc: f64, mr33: f64, mc33: f64, mr22: f64, mc22: f64) -> Interaction {
    h1_interaction_with(pr, pc, mr33, mc33, mr22, mc22, &mut Tr::off())
}

/// [`h1_interaction`] that also records the calculation in `trace` (the
/// demand ratios, the equation chosen and the interaction value).
#[allow(clippy::too_many_arguments)]
pub fn h1_interaction_traced(
    pr: f64,
    pc: f64,
    mr33: f64,
    mc33: f64,
    mr22: f64,
    mc22: f64,
    trace: &mut TraceSection,
) -> Interaction {
    h1_interaction_with(pr, pc, mr33, mc33, mr22, mc22, &mut Tr::on(trace))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn h1_interaction_with(
    pr: f64,
    pc: f64,
    mr33: f64,
    mc33: f64,
    mr22: f64,
    mc22: f64,
    tr: &mut Tr,
) -> Interaction {
    let axial = tr.value(
        "H1.1",
        "Axial demand ratio",
        "Pr/Pc",
        "|{Pr}|/{Pc}",
        &[("Pr", pr, U::Force), ("Pc", pc, U::Force)],
        quotient(pr.abs(), pc),
        U::Dimensionless,
    );
    let flexure_33 = tr.value(
        "H1.1",
        "Flexural demand ratio about axis 3",
        "Mr33/Mc33",
        "|{Mr33}|/{Mc33}",
        &[("Mr33", mr33, U::Moment), ("Mc33", mc33, U::Moment)],
        quotient(mr33.abs(), mc33),
        U::Dimensionless,
    );
    let flexure_22 = tr.value(
        "H1.1",
        "Flexural demand ratio about axis 2",
        "Mr22/Mc22",
        "|{Mr22}|/{Mc22}",
        &[("Mr22", mr22, U::Moment), ("Mc22", mc22, U::Moment)],
        quotient(mr22.abs(), mc22),
        U::Dimensionless,
    );
    let inputs = [
        ("Pr/Pc", axial, U::Dimensionless),
        ("Mr33/Mc33", flexure_33, U::Dimensionless),
        ("Mr22/Mc22", flexure_22, U::Dimensionless),
    ];
    let (ratio, equation) = if axial >= 0.2 {
        tr.note(|| {
            format!(
                "Pr/Pc = {axial:.3} is at least 0.2: equation H1-1a applies (full axial term, \
                 flexural terms scaled by 8/9)."
            )
        });
        let ratio = tr.value(
            "H1-1a",
            "Interaction of axial force and flexure",
            "ratio(H1)",
            "{Pr/Pc} + 8/9·({Mr33/Mc33} + {Mr22/Mc22})",
            &inputs,
            axial + 8.0 / 9.0 * (flexure_33 + flexure_22),
            U::Dimensionless,
        );
        (ratio, "H1-1a")
    } else {
        tr.note(|| {
            format!(
                "Pr/Pc = {axial:.3} is below 0.2: equation H1-1b applies (half the axial term \
                 plus the full flexural terms)."
            )
        });
        let ratio = tr.value(
            "H1-1b",
            "Interaction of axial force and flexure",
            "ratio(H1)",
            "{Pr/Pc}/2 + {Mr33/Mc33} + {Mr22/Mc22}",
            &inputs,
            axial / 2.0 + flexure_33 + flexure_22,
            U::Dimensionless,
        );
        (ratio, "H1-1b")
    };
    Interaction {
        axial,
        flexure_33,
        flexure_22,
        ratio,
        equation,
    }
}

/// F1-1: Cb = 12.5·Mmax / (2.5·Mmax + 3·MA + 4·MB + 3·MC), all moments as
/// absolute values in the unbraced segment (MA, MB, MC at its quarter,
/// centre and three-quarter points). Returns 1.0 for a segment without moment.
pub fn cb_from_moments(m_max: f64, m_a: f64, m_b: f64, m_c: f64) -> f64 {
    cb_from_moments_with(m_max, m_a, m_b, m_c, &mut Tr::off())
}

fn cb_from_moments_with(m_max: f64, m_a: f64, m_b: f64, m_c: f64, tr: &mut Tr) -> f64 {
    let (m_max, m_a, m_b, m_c) = (m_max.abs(), m_a.abs(), m_b.abs(), m_c.abs());
    let denom = 2.5 * m_max + 3.0 * m_a + 4.0 * m_b + 3.0 * m_c;
    if m_max <= 0.0 || denom <= 0.0 {
        tr.note(|| "The segment carries no moment: Cb = 1.".into());
        tr.value(
            "F1-1",
            "Lateral-torsional buckling modification factor",
            "Cb",
            "1",
            &[],
            1.0,
            U::Dimensionless,
        )
    } else {
        tr.value(
            "F1-1",
            "Lateral-torsional buckling modification factor",
            "Cb",
            "12.5·{Mmax}/(2.5·{Mmax} + 3·{MA} + 4·{MB} + 3·{MC})",
            &[
                ("Mmax", m_max, U::Moment),
                ("MA", m_a, U::Moment),
                ("MB", m_b, U::Moment),
                ("MC", m_c, U::Moment),
            ],
            12.5 * m_max / denom,
            U::Dimensionless,
        )
    }
}

/// Linear interpolation of a station diagram at `x` (clamped to its ends).
pub fn interpolate(stations: &[f64], values: &[f64], x: f64) -> f64 {
    let n = stations.len().min(values.len());
    if n == 0 {
        return 0.0;
    }
    if x <= stations[0] {
        return values[0];
    }
    for k in 1..n {
        if x <= stations[k] {
            let (x0, x1) = (stations[k - 1], stations[k]);
            if x1 - x0 <= 0.0 {
                return values[k];
            }
            let t = (x - x0) / (x1 - x0);
            return values[k - 1] + t * (values[k] - values[k - 1]);
        }
    }
    values[n - 1]
}

/// Cb of the unbraced segment `[a, b]` of a moment diagram given at
/// `stations`. Mmax includes the interpolated segment ends and all stations
/// inside the segment.
pub fn cb_for_segment(stations: &[f64], moments: &[f64], a: f64, b: f64) -> f64 {
    cb_for_segment_with(stations, moments, a, b, &mut Tr::off())
}

/// [`cb_for_segment`] that also records the four moments and Cb in `trace`.
pub fn cb_for_segment_traced(
    stations: &[f64],
    moments: &[f64],
    a: f64,
    b: f64,
    trace: &mut TraceSection,
) -> f64 {
    cb_for_segment_with(stations, moments, a, b, &mut Tr::on(trace))
}

pub(crate) fn cb_for_segment_with(
    stations: &[f64],
    moments: &[f64],
    a: f64,
    b: f64,
    tr: &mut Tr,
) -> f64 {
    let len = b - a;
    if len <= 0.0 {
        tr.note(|| "Zero-length segment: Cb = 1.".into());
        return tr.value(
            "F1-1",
            "Lateral-torsional buckling modification factor",
            "Cb",
            "1",
            &[],
            1.0,
            U::Dimensionless,
        );
    }
    let at = |x: f64| interpolate(stations, moments, x).abs();
    let m_max = stations
        .iter()
        .zip(moments)
        .filter(|(x, _)| **x > a && **x < b)
        .map(|(_, m)| m.abs())
        .fold(at(a).max(at(b)), f64::max);
    let (m_a, m_b, m_c) = (at(a + 0.25 * len), at(a + 0.5 * len), at(a + 0.75 * len));
    tr.note(|| {
        "Moment magnitudes are read from the analysis diagram of the segment (interpolated \
         between output stations)."
            .into()
    });
    tr.given(
        "Largest moment magnitude in the segment",
        "Mmax",
        m_max,
        U::Moment,
    );
    tr.given(
        "Moment magnitude at the quarter point",
        "MA",
        m_a,
        U::Moment,
    );
    tr.given("Moment magnitude at the centre", "MB", m_b, U::Moment);
    tr.given(
        "Moment magnitude at the three-quarter point",
        "MC",
        m_c,
        U::Moment,
    );
    cb_from_moments_with(m_max, m_a, m_b, m_c, tr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn h1_switches_at_axial_ratio_0_2() {
        // Pc = 1000, Mc33 = 500, Mc22 = 200; Mr33 = 200, Mr22 = 40 →
        // flexural sum = 0.4 + 0.2 = 0.6.
        // Pr = 190 → 0.19 < 0.2: H1-1b = 0.19/2 + 0.6 = 0.695
        let r = h1_interaction(190.0, 1000.0, 200.0, 500.0, 40.0, 200.0);
        assert_eq!(r.equation, "H1-1b");
        assert!((r.ratio - 0.695).abs() < 1e-12);
        // Pr = 200 → 0.2: H1-1a = 0.2 + 8/9·0.6 = 0.2 + 0.533333 = 0.733333
        let r = h1_interaction(200.0, 1000.0, 200.0, 500.0, 40.0, 200.0);
        assert_eq!(r.equation, "H1-1a");
        assert!((r.ratio - 0.733_333_333).abs() < 1e-8);
        // Pr = 210 → 0.21: H1-1a = 0.21 + 0.533333 = 0.743333
        let r = h1_interaction(-210.0, 1000.0, -200.0, 500.0, 40.0, 200.0);
        assert_eq!(r.equation, "H1-1a");
        assert!((r.ratio - 0.743_333_333).abs() < 1e-8);
        // The two forms do not meet at 0.2 (0.1 + 0.6 = 0.7 vs 0.7333), so the
        // jump at the switch is expected.
    }

    #[test]
    fn cb_uniform_load_and_uniform_moment() {
        // Parabolic diagram M(x) = x(L − x) on L = 8 sampled at 0.5 m steps:
        // Mmax = 16, MA = MC = 12, MB = 16 → Cb = 12.5·16/(40 + 36 + 64 + 36) = 200/176 = 1.13636
        let xs: Vec<f64> = (0..=16).map(|k| 0.5 * k as f64).collect();
        let ms: Vec<f64> = xs.iter().map(|x| x * (8.0 - x)).collect();
        assert!((cb_for_segment(&xs, &ms, 0.0, 8.0) - 200.0 / 176.0).abs() < 1e-12);
        // Uniform moment → Cb = 1.
        let flat = vec![5.0; xs.len()];
        assert!((cb_for_segment(&xs, &flat, 0.0, 8.0) - 1.0).abs() < 1e-12);
        // Left half [0, 4] of the parabola: Mmax = 16 (x = 4), MA = M(1) = 7,
        // MB = M(2) = 12, MC = M(3) = 15 → 200/(40 + 21 + 48 + 45) = 200/154 = 1.29870
        assert!((cb_for_segment(&xs, &ms, 0.0, 4.0) - 200.0 / 154.0).abs() < 1e-12);
        // Linear diagram 0 → M (single curvature, one end zero):
        // Mmax = 1, MA = 0.25, MB = 0.5, MC = 0.75 → 12.5/(2.5 + 0.75 + 2 + 2.25) = 12.5/7.5 = 1.6667
        let lin: Vec<f64> = xs.iter().map(|x| x / 8.0).collect();
        assert!((cb_for_segment(&xs, &lin, 0.0, 8.0) - 12.5 / 7.5).abs() < 1e-12);
    }
}
