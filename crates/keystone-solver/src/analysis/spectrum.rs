//! Response spectrum analysis by modal superposition, with the code rules
//! of a case ([`SpectrumRules`]): scaling of each horizontal direction to the
//! static base shear and the static accidental torsion added to it.
//!
//! The rules act per direction before the directional combination: the
//! modally combined response R_d of direction d becomes
//! f_d·R_d + |T_d|, with f_d the force (or displacement) factor and T_d the
//! static result of the direction's torsion pattern (moments for +e; the
//! absolute value covers both signs of the eccentricity). Modal combination
//! is positively homogeneous, so scaling after it equals scaling the
//! direction's ground acceleration.

use crate::error::AnalysisError;
use crate::results::{ModalResult, SpectrumDirection, SpectrumModeRow, SpectrumResult, SpectrumRulesResult, StaticResult};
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

/// What the code rules of a case do to the combined response of each
/// direction (X, Y, Z): factors on forces and displacements and the
/// absolute static torsion effects added.
#[derive(Debug, Clone)]
pub(crate) struct Adjust {
    pub force: [f64; 3],
    pub displacement: [f64; 3],
    pub torsion: [Option<Vec<f64>>; 3],
}

impl Adjust {
    /// The adjustments recorded in a case result, for quantities `values`
    /// derived linearly from a static result (e.g. section cut forces, all
    /// forces: the force factors apply).
    pub(crate) fn from_result(rules: &SpectrumRulesResult, values: impl Fn(&StaticResult) -> Vec<f64>) -> Self {
        let mut a = Self { force: [1.0; 3], displacement: [1.0; 3], torsion: [None, None, None] };
        for d in &rules.directions {
            a.force[d.direction] = d.force_factor;
            a.displacement[d.direction] = d.displacement_factor;
        }
        for (d, t) in &rules.torsion {
            a.torsion[*d] = Some(values(t));
        }
        a
    }
}

/// Modal response factor Γ·a/ω² of mode `m` in direction `dir`.
fn modal_factor(m: &crate::results::Mode, accel: f64, dir: usize) -> f64 {
    let w2 = m.circular_frequency * m.circular_frequency;
    if w2 > 0.0 { m.participation_factor[dir] * accel / w2 } else { 0.0 }
}

/// The peak (non-negative) response of quantities whose values per mode
/// shape are `shapes[mode]`: modal then directional combination, exactly as
/// the case's results are combined, with the case's rules (`adjust`;
/// `mask` marks displacement values, `None`: all are forces). Used for the
/// case itself (every result value) and for quantities derived linearly from
/// its mode shapes, such as section cut forces.
#[allow(clippy::too_many_arguments)]
pub(crate) fn combine_spectrum(
    modal: &ModalResult,
    accel: &[[f64; 3]],
    shapes: &[Vec<f64>],
    loads: &[SpectrumLoad],
    modal_combination: ModalCombination,
    directional_combination: DirectionalCombination,
    damping: f64,
    adjust: Option<&Adjust>,
    mask: Option<&[bool]>,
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
                let factor = modal_factor(m, accel[k][dir], dir);
                shape.iter().map(|v| v * factor).collect()
            })
            .collect();
        let mut combined = combine_modes(&responses, &omegas, modal_combination, damping);
        if let Some(a) = adjust {
            let torsion = a.torsion[dir].as_deref();
            for (k, x) in combined.iter_mut().enumerate() {
                let displacement = mask.is_some_and(|m| m.get(k).copied().unwrap_or(false));
                *x *= if displacement { a.displacement[dir] } else { a.force[dir] };
                if let Some(t) = torsion.and_then(|t| t.get(k)) {
                    *x += t.abs();
                }
            }
        }
        per_direction.push(combined);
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
/// holds their values per mode shape of the case's modal results; `adjust`
/// the case's rules as recorded in its result (forces).
pub(crate) fn spectrum_peaks(model: &Model, case: &LoadCase, modal: &ModalResult, shapes: &[Vec<f64>], adjust: Option<&Adjust>) -> Result<Vec<f64>, AnalysisError> {
    let LoadCaseKind::ResponseSpectrum { loads, modal_combination, directional_combination, damping, .. } = &case.kind else {
        return Err(AnalysisError::Spectrum(format!("case '{}' is not a response spectrum case", case.name)));
    };
    let accel = mode_accelerations(model, &case.name, modal, loads)?;
    Ok(combine_spectrum(modal, &accel, shapes, loads, *modal_combination, *directional_combination, *damping, adjust, None))
}

/// Base shear of direction `dir` from that direction's excitation alone:
/// the modal combination of the modes' base reactions in `dir` (Vt of ASCE
/// 7-22 12.9.1.4). Equal to the combination of the modal base shears
/// Γ²·a for mass-normalised modes when all mass sits on free joints.
pub fn direction_base_shear(modal: &ModalResult, accel: &[[f64; 3]], dir: usize, method: ModalCombination, damping: f64) -> f64 {
    let omegas: Vec<f64> = modal.modes.iter().map(|m| m.circular_frequency).collect();
    let responses: Vec<Vec<f64>> =
        modal.modes.iter().enumerate().map(|(k, m)| vec![m.shape.base_reaction[dir] * modal_factor(m, accel[k][dir], dir)]).collect();
    combine_modes(&responses, &omegas, method, damping).first().copied().unwrap_or(0.0)
}

/// The static torsion of one direction, solved by the caller.
pub struct TorsionStatic {
    pub direction: usize,
    pub pattern: String,
    pub result: StaticResult,
}

fn kn(v: f64) -> String {
    format!("{:.2} kN", v / 1e3)
}

/// Applies a case's rules: per horizontal direction loaded by the case, Vt,
/// V, the factors and the torsion; with the trace.
#[allow(clippy::too_many_arguments)]
fn evaluate_rules(
    model: &Model,
    case_name: &str,
    modal: &ModalResult,
    accel: &[[f64; 3]],
    loads: &[SpectrumLoad],
    modal_combination: ModalCombination,
    damping: f64,
    rules: &SpectrumRules,
    torsion: Vec<TorsionStatic>,
    values: usize,
) -> Result<(Adjust, SpectrumRulesResult), AnalysisError> {
    let err = |s: String| AnalysisError::Spectrum(format!("case '{case_name}': {s}"));
    let mut adjust = Adjust { force: [1.0; 3], displacement: [1.0; 3], torsion: [None, None, None] };
    let mut out = SpectrumRulesResult { directions: Vec::new(), trace: Vec::new(), torsion: Vec::new() };
    let seismic = model.seismic.as_ref();
    let label = ["X", "Y"];
    for dir in 0..2 {
        if !loads.iter().any(|l| l.direction == dir && l.scale != 0.0) {
            continue;
        }
        let dl = label[dir];
        let vt = direction_base_shear(modal, accel, dir, modal_combination, damping);
        let t = &mut out.trace;
        t.push(format!("Direction {dl}: spectrum base shear Vt = {} ({} of the modes' base reactions in {dl} under the {dl} excitation).", kn(vt), modal_combination.label()));
        let mut row = SpectrumDirection { direction: dir, spectrum_base_shear: vt, static_base_shear: None, force_factor: 1.0, displacement_factor: 1.0, torsion: None };
        if let Some(s) = &rules.scaling {
            let generated = seismic.and_then(|d| d.generated_direction(dir));
            let (v, source) = match (s.base_shear[dir], generated) {
                (Some(v), _) => (v, "given".to_string()),
                (None, Some(g)) => {
                    let code = seismic.map_or("", |d| d.code.label());
                    let eq = if g.governing.is_empty() { String::new() } else { format!(", coefficient by Eq. {}", g.governing) };
                    (g.base_shear, format!("seismic loads {code}{eq}"))
                }
                (None, None) => {
                    return Err(err(format!(
                        "scaling to the static base shear in {dl} needs the seismic loads generated in {dl} (Define › Seismic loads…) or a given base shear in the case"
                    )));
                }
            };
            t.push(format!("Static base shear V = {} ({source}).", kn(v)));
            if !(vt > 0.0) {
                return Err(err(format!("the spectrum gives no base shear in {dl} (no mass or no acceleration in {dl}): it cannot be scaled to V")));
            }
            let target = s.ratio * v;
            let ratio_text = format!("{:.0} %", s.ratio * 100.0);
            if vt < target {
                row.force_factor = target / vt;
                t.push(format!(
                    "ASCE 7-22 12.9.1.4.1: Vt = {} < {ratio_text} of V = {}: forces × {ratio_text}·V/Vt = {:.4}.",
                    kn(vt),
                    kn(target),
                    row.force_factor
                ));
            } else {
                t.push(format!("ASCE 7-22 12.9.1.4.1: Vt ≥ {ratio_text} of V = {}: forces not scaled (factor 1; no reduction is applied).", kn(target)));
            }
            row.displacement_factor = match s.displacements {
                DisplacementScaling::Unscaled => {
                    t.push("Displacements: not scaled (chosen).".into());
                    1.0
                }
                DisplacementScaling::AsForces => {
                    t.push(format!("Displacements: scaled as the forces (chosen), × {:.4}.", row.force_factor));
                    row.force_factor
                }
                DisplacementScaling::CodeMinimum => match (s.base_shear[dir], generated) {
                    (None, Some(g)) if g.minimum && vt < g.base_shear => {
                        let f = g.base_shear / vt;
                        t.push(format!(
                            "ASCE 7-22 12.9.1.4.2: Cs is set by the minimum (Eq. {}) and Vt < Cs·W = {}: displacements × Cs·W/Vt = {f:.4}.",
                            g.governing,
                            kn(g.base_shear)
                        ));
                        f
                    }
                    (None, Some(g)) if g.minimum => {
                        t.push(format!("ASCE 7-22 12.9.1.4.2: Cs is set by the minimum (Eq. {}) but Vt ≥ Cs·W: displacements not scaled.", g.governing));
                        1.0
                    }
                    (None, Some(_)) => {
                        t.push("ASCE 7-22 12.9.1.4.2: Cs is not set by the minimum equation: displacements not scaled.".into());
                        1.0
                    }
                    _ => {
                        t.push("ASCE 7-22 12.9.1.4.2: with a given V it is not known whether the minimum Cs governs: displacements not scaled (choose 'as the forces' if it does).".into());
                        1.0
                    }
                },
            };
            row.static_base_shear = Some(v);
        }
        if rules.torsion {
            let Some(ts) = torsion.iter().find(|x| x.direction == dir) else {
                return Err(err(format!(
                    "accidental torsion in {dl} needs the torsion pattern of the seismic loads: generate them with accidental torsion and 'Torsion patterns for response spectrum cases' (Define › Seismic loads…), or switch accidental torsion off in this case"
                )));
            };
            let flat = ts.result.flatten();
            if flat.len() != values {
                return Err(err("the static torsion results do not match the mode shapes".into()));
            }
            t.push(format!(
                "Accidental torsion: the effects of pattern {} (storey moments e·Fi with Fi of the static distribution) are added to the {dl} results with either sign (ASCE 7-22 12.9.1.5 with 12.8.4.2; EN 1998-1 4.3.3.3.3); they are not scaled.",
                ts.pattern
            ));
            adjust.torsion[dir] = Some(flat);
            row.torsion = Some(ts.pattern.clone());
        }
        adjust.force[dir] = row.force_factor;
        adjust.displacement[dir] = row.displacement_factor;
        out.directions.push(row);
    }
    if rules.scaling.is_some() {
        out.trace.push("Displacements are those of the analysis (elastic, δxe); the design values need Cd/Ie (ASCE 7-22 12.9.1.2, 12.8.6) or q (EN 1998-1 4.3.4), which the storey drift check applies.".into());
    }
    out.torsion = torsion.into_iter().filter(|t| adjust.torsion[t.direction].is_some()).map(|t| (t.direction, t.result)).collect();
    Ok((adjust, out))
}

#[allow(clippy::too_many_arguments)]
pub fn response_spectrum(
    model: &Model,
    case_name: &str,
    modal: &ModalResult,
    loads: &[SpectrumLoad],
    modal_combination: ModalCombination,
    directional_combination: DirectionalCombination,
    damping: f64,
    rules: &SpectrumRules,
    torsion: Vec<TorsionStatic>,
) -> Result<SpectrumResult, AnalysisError> {
    let first = modal
        .modes
        .first()
        .ok_or_else(|| AnalysisError::Spectrum(format!("case '{case_name}': the modal case produced no modes")))?;
    let template = &first.shape;
    let shapes: Vec<Vec<f64>> = modal.modes.iter().map(|m| m.shape.flatten()).collect();
    let accel = mode_accelerations(model, case_name, modal, loads)?;
    let (adjust, applied) = if rules.is_off() {
        (None, None)
    } else {
        let n = shapes.first().map_or(0, Vec::len);
        let (a, r) = evaluate_rules(model, case_name, modal, &accel, loads, modal_combination, damping, rules, torsion, n)?;
        (Some(a), Some(r))
    };
    let mask = adjust.as_ref().map(|_| template.displacement_mask());
    let combined = combine_spectrum(modal, &accel, &shapes, loads, modal_combination, directional_combination, damping, adjust.as_ref(), mask.as_deref());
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
    Ok(SpectrumResult { max, min, modes, rules: applied })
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
