//! Response spectrum analysis by modal superposition.

use crate::error::AnalysisError;
use crate::results::{ModalResult, SpectrumModeRow, SpectrumResult};
use keystone_core::*;

/// Correlation coefficient between modes i and j for CQC (equal modal damping).
pub fn cqc_rho(wi: f64, wj: f64, zeta: f64) -> f64 {
    if wi <= 0.0 || wj <= 0.0 {
        return 0.0;
    }
    let b = wj / wi;
    let num = 8.0 * zeta * zeta * (1.0 + b) * b.powf(1.5);
    let den = (1.0 - b * b).powi(2) + 4.0 * zeta * zeta * b * (1.0 + b).powi(2);
    if den <= 0.0 { 1.0 } else { num / den }
}

/// Combines per-mode response vectors into a non-negative peak estimate.
fn combine_modes(responses: &[Vec<f64>], omegas: &[f64], method: ModalCombination, zeta: f64) -> Vec<f64> {
    let n = responses.first().map_or(0, Vec::len);
    let mut out = vec![0.0; n];
    match method {
        ModalCombination::Abs => {
            for r in responses {
                for (o, v) in out.iter_mut().zip(r) {
                    *o += v.abs();
                }
            }
        }
        ModalCombination::Srss => {
            for r in responses {
                for (o, v) in out.iter_mut().zip(r) {
                    *o += v * v;
                }
            }
            out.iter_mut().for_each(|o| *o = o.sqrt());
        }
        ModalCombination::Cqc => {
            for (i, ri) in responses.iter().enumerate() {
                for (o, v) in out.iter_mut().zip(ri) {
                    *o += v * v;
                }
                for (j, rj) in responses.iter().enumerate().skip(i + 1) {
                    let rho = cqc_rho(omegas[i], omegas[j], zeta);
                    if rho.abs() < 1e-12 {
                        continue;
                    }
                    for ((o, a), b) in out.iter_mut().zip(ri).zip(rj) {
                        *o += 2.0 * rho * a * b;
                    }
                }
            }
            out.iter_mut().for_each(|o| *o = o.max(0.0).sqrt());
        }
    }
    out
}

/// Ground acceleration per mode and direction (m/s²).
fn mode_accelerations(model: &Model, case_name: &str, modal: &ModalResult, loads: &[SpectrumLoad]) -> Result<Vec<[f64; 3]>, AnalysisError> {
    let mut accel = vec![[0.0f64; 3]; modal.modes.len()];
    for l in loads {
        let f = model
            .spectra
            .get(l.function)
            .ok_or_else(|| AnalysisError::Spectrum(format!("case '{case_name}': missing spectrum function")))?;
        for (k, m) in modal.modes.iter().enumerate() {
            let t = if m.period.is_finite() { m.period } else { 0.0 };
            accel[k][l.direction] += f.kind.sa(t) * GRAVITY * l.scale;
        }
    }
    Ok(accel)
}

/// The peak (non-negative) response of quantities whose values per mode
/// shape are `shapes[mode]`: modal then directional combination, exactly as
/// the case's results are combined. Used for the case itself (every result
/// value) and for quantities derived linearly from its mode shapes, such as
/// section cut forces.
pub(crate) fn combine_spectrum(
    modal: &ModalResult,
    accel: &[[f64; 3]],
    shapes: &[Vec<f64>],
    loads: &[SpectrumLoad],
    modal_combination: ModalCombination,
    directional_combination: DirectionalCombination,
    damping: f64,
) -> Vec<f64> {
    let omegas: Vec<f64> = modal.modes.iter().map(|m| m.circular_frequency).collect();
    let mut per_direction: Vec<Vec<f64>> = Vec::new();
    for dir in 0..3 {
        if !loads.iter().any(|l| l.direction == dir) {
            continue;
        }
        let responses: Vec<Vec<f64>> = modal
            .modes
            .iter()
            .zip(shapes)
            .enumerate()
            .map(|(k, (m, shape))| {
                let w2 = m.circular_frequency * m.circular_frequency;
                let factor = if w2 > 0.0 { m.participation_factor[dir] * accel[k][dir] / w2 } else { 0.0 };
                shape.iter().map(|v| v * factor).collect()
            })
            .collect();
        per_direction.push(combine_modes(&responses, &omegas, modal_combination, damping));
    }

    let n = shapes.first().map_or(0, Vec::len);
    (0..n)
        .map(|k| {
            let vals = per_direction.iter().map(|d| d[k]);
            match directional_combination {
                DirectionalCombination::Srss => vals.map(|v| v * v).sum::<f64>().sqrt(),
                DirectionalCombination::Abs => vals.sum(),
                DirectionalCombination::Percent30 => {
                    let all: Vec<f64> = vals.collect();
                    let total: f64 = all.iter().sum();
                    all.iter().map(|&v| v + 0.3 * (total - v)).fold(0.0, f64::max)
                }
            }
        })
        .collect()
}

/// Peak response of linear quantities of a response spectrum case: `shapes`
/// holds their values per mode shape of the case's modal results.
pub(crate) fn spectrum_peaks(model: &Model, case: &LoadCase, modal: &ModalResult, shapes: &[Vec<f64>]) -> Result<Vec<f64>, AnalysisError> {
    let LoadCaseKind::ResponseSpectrum { loads, modal_combination, directional_combination, damping, .. } = &case.kind else {
        return Err(AnalysisError::Spectrum(format!("case '{}' is not a response spectrum case", case.name)));
    };
    let accel = mode_accelerations(model, &case.name, modal, loads)?;
    Ok(combine_spectrum(modal, &accel, shapes, loads, *modal_combination, *directional_combination, *damping))
}

pub fn response_spectrum(
    model: &Model,
    case_name: &str,
    modal: &ModalResult,
    loads: &[SpectrumLoad],
    modal_combination: ModalCombination,
    directional_combination: DirectionalCombination,
    damping: f64,
) -> Result<SpectrumResult, AnalysisError> {
    let first = modal
        .modes
        .first()
        .ok_or_else(|| AnalysisError::Spectrum(format!("case '{case_name}': the modal case produced no modes")))?;
    let template = &first.shape;
    let shapes: Vec<Vec<f64>> = modal.modes.iter().map(|m| m.shape.flatten()).collect();
    let accel = mode_accelerations(model, case_name, modal, loads)?;
    let combined = combine_spectrum(modal, &accel, &shapes, loads, modal_combination, directional_combination, damping);
    let negative: Vec<f64> = combined.iter().map(|v| -v).collect();

    let modes = modal
        .modes
        .iter()
        .zip(&accel)
        .map(|(m, a)| SpectrumModeRow { period: m.period, acceleration: [a[0] / GRAVITY, a[1] / GRAVITY, a[2] / GRAVITY] })
        .collect();
    let mut max = template.with_values(&combined);
    let mut min = template.with_values(&negative);
    // Modal results are converged to ~1e-10, so smaller relative values are noise.
    max.clean_roundoff(1e-8);
    min.clean_roundoff(1e-8);
    Ok(SpectrumResult { max, min, modes })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rho_properties() {
        assert!((cqc_rho(10.0, 10.0, 0.05) - 1.0).abs() < 1e-12);
        // Symmetric in i, j.
        assert!((cqc_rho(10.0, 12.0, 0.05) - cqc_rho(12.0, 10.0, 0.05)).abs() < 1e-12);
        // Well-separated modes are nearly uncorrelated; close modes strongly correlated.
        assert!(cqc_rho(10.0, 30.0, 0.05) < 0.01);
        assert!(cqc_rho(10.0, 10.5, 0.05) > 0.7);
        // Without damping, CQC reduces to SRSS.
        assert_eq!(cqc_rho(10.0, 11.0, 0.0), 0.0);
    }
}
