//! Solver parity (roadmap P2): `analyze` that runs the model with both
//! equation solvers, checks that they agree and returns the result for the
//! model's own option (the skyline for `Auto`: every test model is small).
//!
//! Agreement means: the same error (so mechanisms and buckling name the same
//! joint and DOF), the same warnings (so ill-conditioning names the same
//! joints), the same counts, and every number within the tolerance of its
//! [`Class`]: relative to the larger of the two values, with an absolute floor
//! of a fraction of the largest value of that quantity in the results (for
//! values that are round-off of zero).
//!
//! Test files use it with `mod parity; use parity::analyze;`, which shadows
//! `keystone_solver::analyze` from the glob import; their assertions are
//! unchanged and apply to the reference result. Set `KEYSTONE_PARITY_REPORT=1`
//! to print the largest differences per class.

#![allow(dead_code)]

use keystone_core::{EquationSolver, Model};
use keystone_solver::{AnalysisError, AnalysisResults};
use serde_json::Value;
use std::collections::HashMap;

/// What a number is, for its tolerance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
    /// Everything solved directly: static, P-Delta, direct analysis and time
    /// history (direct integration, and modal superposition, which in the
    /// tests stays well inside this tolerance).
    Direct,
    /// Eigenvalues, periods and frequencies. Subspace iteration stops when the
    /// eigenvalues change by less than 1e-10 per iteration; where it converges
    /// slowly the error is larger (8e-9 seen on a cantilever with two equal
    /// bending modes, where the sparse solver landed on the exact period and
    /// the skyline 8e-9 off).
    Eigenvalue,
    /// Response spectrum results and combinations that include them: they
    /// inherit the eigenvalues' accuracy, and in values that should be zero
    /// by symmetry the mode shapes' (below; 6e-7 of the scale seen).
    Spectrum,
    /// Mode shapes and what one mode gives (participation factors, mass
    /// ratios, the mode's forces and reactions). The iteration stops on the
    /// eigenvalues, which are accurate to the square of the vectors' error, so
    /// the highest modes asked for (the slowest to converge) have vectors
    /// accurate to about 1e-5 only: on a space frame, mode 10 of 12 (1 % from
    /// the next eigenvalue) has a base moment that is zero by symmetry at
    /// 1.2e-5 of the largest modal base moment in the skyline results.
    ModeShape,
}

impl Class {
    /// (relative tolerance, absolute floor as a fraction of the quantity's scale).
    pub fn tolerance(self) -> (f64, f64) {
        match self {
            Class::Direct => (1e-9, 1e-9),
            Class::Eigenvalue => (1e-7, 1e-7),
            Class::Spectrum => (1e-7, 1e-5),
            Class::ModeShape => (1e-4, 1e-4),
        }
    }

    /// `spectrum`: the results have response spectrum cases (which
    /// combinations may include).
    fn of(key: &str, spectrum: bool) -> Self {
        match key.split_once(".Modal.modes[#].") {
            Some((_, field)) if ["period", "frequency", "circular_frequency", "eigenvalue"].contains(&field) => {
                Class::Eigenvalue
            }
            Some(_) => Class::ModeShape,
            None if key.contains(".Spectrum.") => Class::Spectrum,
            None if spectrum && (key.starts_with("[#].#.max") || key.starts_with("[#].#.min")) => Class::Spectrum,
            None => Class::Direct,
        }
    }
}

pub fn analyze(model: &Model) -> Result<AnalysisResults, AnalysisError> {
    let run = |solver: EquationSolver| {
        let mut m = model.clone();
        m.options.equation_solver = solver;
        keystone_solver::analyze(&m)
    };
    let skyline = run(EquationSolver::Skyline);
    let sparse = run(EquationSolver::Sparse);
    let label = model.title.clone();
    assert_same(&skyline, &sparse, &label);
    if model.options.equation_solver == EquationSolver::Sparse { sparse } else { skyline }
}

/// Panics unless both outcomes agree; returns the largest differences per class.
pub fn assert_same(
    skyline: &Result<AnalysisResults, AnalysisError>,
    sparse: &Result<AnalysisResults, AnalysisError>,
    label: &str,
) -> HashMap<Class, Difference> {
    match (skyline, sparse) {
        (Err(a), Err(b)) => {
            assert_eq!(a, b, "{label}: the solvers report different errors");
            HashMap::new()
        }
        (Ok(a), Ok(b)) => {
            assert_eq!(a.warnings, b.warnings, "{label}: the solvers report different warnings");
            let (sa, sb) = (&a.stats, &b.stats);
            assert_eq!(
                (sa.joints, sa.frames, sa.frame_elements, sa.areas, sa.equations, sa.profile, sa.pdelta_iterations),
                (sb.joints, sb.frames, sb.frame_elements, sb.areas, sb.equations, sb.profile, sb.pdelta_iterations),
                "{label}: different counts"
            );
            let mut va = serde_json::to_value((&a.cases, &a.combos)).unwrap();
            let mut vb = serde_json::to_value((&b.cases, &b.combos)).unwrap();
            align_mode_signs(&va, &mut vb);
            merge_repeated_modes(&mut va);
            merge_repeated_modes(&mut vb);
            let d = compare_values(&va, &vb).unwrap_or_else(|e| panic!("{label}: {e}"));
            if std::env::var_os("KEYSTONE_PARITY_REPORT").is_some() {
                let mut classes: Vec<_> = d.iter().collect();
                classes.sort_by_key(|(c, _)| **c);
                for (class, d) in classes {
                    eprintln!(
                        "parity {label:?} {} eq {class:?}: relative {:.2e} ({}), of scale {:.2e} ({})",
                        sa.equations, d.relative, d.where_relative, d.scaled, d.where_scaled
                    );
                }
            }
            d
        }
        (a, b) => panic!(
            "{label}: one solver failed: skyline {:?}, sparse {:?}",
            a.as_ref().err(),
            b.as_ref().err()
        ),
    }
}

/// A mode shape is defined up to its sign, and which sign a solver returns
/// follows round-off (the signs of tiny off-diagonal terms in the projected
/// eigenproblem). Flip `b`'s modes (shape and participation factors) to the
/// sign of `a`'s before comparing.
fn align_mode_signs(a: &Value, b: &mut Value) {
    match (a, b) {
        (Value::Object(ma), Value::Object(mb)) => {
            if let (Some(Value::Array(modes_a)), Some(Value::Array(modes_b))) =
                (ma.get("Modal").map(|m| &m["modes"]), mb.get_mut("Modal").map(|m| &mut m["modes"]))
            {
                for (x, y) in modes_a.iter().zip(modes_b.iter_mut()) {
                    let mut ux = Vec::new();
                    let mut uy = Vec::new();
                    numbers(&x["shape"]["displacements"], &mut ux);
                    numbers(&y["shape"]["displacements"], &mut uy);
                    if ux.iter().zip(&uy).map(|(p, q)| p * q).sum::<f64>() < 0.0 {
                        negate(&mut y["shape"]);
                        negate(&mut y["participation_factor"]);
                    }
                }
            }
            for (k, va) in ma {
                if k != "Modal" {
                    if let Some(vb) = mb.get_mut(k) {
                        align_mode_signs(va, vb);
                    }
                }
            }
        }
        (Value::Array(xa), Value::Array(xb)) => xa.iter().zip(xb.iter_mut()).for_each(|(p, q)| align_mode_signs(p, q)),
        _ => {}
    }
}

fn numbers(v: &Value, out: &mut Vec<f64>) {
    match v {
        Value::Number(n) => out.push(n.as_f64().unwrap()),
        Value::Array(items) => items.iter().for_each(|i| numbers(i, out)),
        Value::Object(map) => map.values().for_each(|i| numbers(i, out)),
        _ => {}
    }
}

fn negate(v: &mut Value) {
    match v {
        Value::Number(n) => *v = serde_json::json!(-n.as_f64().unwrap()),
        Value::Array(items) => items.iter_mut().for_each(negate),
        // Station positions are not results.
        Value::Object(map) => map.iter_mut().filter(|(k, _)| *k != "stations").for_each(|(_, v)| negate(v)),
        _ => {}
    }
}

/// Modes whose eigenvalues agree to this relative tolerance form one
/// eigenspace (for example the two sway modes of a symmetric building).
const REPEATED: f64 = 1e-6;

/// Within a repeated eigenvalue only the eigenspace is defined: any rotation
/// of its mode shapes is as correct as another, and round-off decides which
/// one a solver returns. For the modes of such a group, replace what depends
/// on that choice (shapes, participation factors, mass ratios per mode) with
/// what does not (the group's total mass ratios). Periods and eigenvalues stay.
/// Spectrum and time history results are not touched: they combine all modes,
/// and with CQC (or modal superposition) a rotation within a group of equal
/// frequencies does not change them.
fn merge_repeated_modes(v: &mut Value) {
    match v {
        Value::Object(map) => {
            if let Some(Value::Object(modal)) = map.get_mut("Modal") {
                if let Some(Value::Array(modes)) = modal.get_mut("modes") {
                    merge_groups(modes);
                }
            }
            map.values_mut().for_each(merge_repeated_modes);
        }
        Value::Array(items) => items.iter_mut().for_each(merge_repeated_modes),
        _ => {}
    }
}

fn merge_groups(modes: &mut [Value]) {
    let eigenvalue = |m: &Value| m["eigenvalue"].as_f64().unwrap_or(f64::NAN);
    let mut start = 0;
    while start < modes.len() {
        let mut end = start + 1;
        while end < modes.len() {
            let (a, b) = (eigenvalue(&modes[end - 1]), eigenvalue(&modes[end]));
            if (a - b).abs() <= REPEATED * a.abs().max(b.abs()) {
                end += 1;
            } else {
                break;
            }
        }
        if end - start > 1 {
            let ratios: Vec<f64> = (0..6)
                .map(|d| modes[start..end].iter().map(|m| m["mass_ratio"][d].as_f64().unwrap()).sum())
                .collect();
            let cumulative = modes[end - 1]["cumulative_ratio"].clone();
            // A group that ends the list may continue past the modes asked
            // for: then even its total depends on which part was returned.
            let cut = end == modes.len();
            for m in &mut modes[start..end] {
                m["shape"] = Value::Null;
                m["participation_factor"] = Value::Null;
                m["mass_ratio"] = if cut { Value::Null } else { serde_json::json!(ratios) };
                m["cumulative_ratio"] = if cut { Value::Null } else { cumulative.clone() };
            }
        }
        start = end;
    }
}

#[derive(Debug, Clone, Default)]
pub struct Difference {
    /// Largest |a − b| / max(|a|, |b|) over significant values (at least
    /// 10⁻³ of their quantity's scale).
    pub relative: f64,
    pub where_relative: String,
    /// Largest |a − b| / scale of the quantity.
    pub scaled: f64,
    pub where_scaled: String,
}

/// Compares two result trees number by number (see the module documentation).
pub fn compare_values(a: &Value, b: &Value) -> Result<HashMap<Class, Difference>, String> {
    let mut na = Vec::new();
    let mut nb = Vec::new();
    flatten(a, &mut String::new(), &mut String::new(), &mut na)?;
    flatten(b, &mut String::new(), &mut String::new(), &mut nb)?;
    if na.len() != nb.len() {
        return Err(format!("different result shapes ({} and {} values)", na.len(), nb.len()));
    }
    let mut scale: HashMap<&str, f64> = HashMap::new();
    for (key, _, v) in &na {
        let s = scale.entry(key.as_str()).or_insert(0.0);
        *s = s.max(v.abs());
    }
    let spectrum = na.iter().any(|(k, _, _)| k.contains(".Spectrum."));
    let mut worst: HashMap<Class, Difference> = HashMap::new();
    for ((key, path, x), (key_b, path_b, y)) in na.iter().zip(&nb) {
        if path != path_b || key != key_b {
            return Err(format!("different results at {path}: {key} / {key_b}"));
        }
        if x == y || (x.is_nan() && y.is_nan()) {
            continue;
        }
        let class = Class::of(key, spectrum);
        let (tol, floor) = class.tolerance();
        let diff = (x - y).abs();
        let size = x.abs().max(y.abs());
        let s = scale[key.as_str()];
        if !(diff <= tol * size || diff <= floor * s) {
            return Err(format!(
                "{path}: skyline {x:e}, sparse {y:e} (relative difference {:.2e}, {:.2e} of the scale {s:.3e}; {class:?} tolerance {tol:e}, floor {floor:e})",
                diff / size,
                diff / s
            ));
        }
        let w = worst.entry(class).or_default();
        if size >= 1e-3 * s && diff / size > w.relative {
            w.relative = diff / size;
            w.where_relative = path.clone();
        }
        if diff / s > w.scaled {
            w.scaled = diff / s;
            w.where_scaled = path.clone();
        }
    }
    Ok(worst)
}

/// (quantity key, full path, value) of every number; strings, booleans and
/// nulls must match exactly. The quantity key drops ids and array indices, so
/// for example all joint displacements (translations and rotations) share one
/// scale, as do the six base reaction components.
fn flatten(v: &Value, key: &mut String, path: &mut String, out: &mut Vec<(String, String, f64)>) -> Result<(), String> {
    match v {
        Value::Number(n) => out.push((key.clone(), path.clone(), n.as_f64().unwrap())),
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                let (kl, pl) = (key.len(), path.len());
                key.push_str("[#]");
                path.push_str(&format!("[{i}]"));
                flatten(item, key, path, out)?;
                key.truncate(kl);
                path.truncate(pl);
            }
        }
        Value::Object(map) => {
            for (k, item) in map {
                let (kl, pl) = (key.len(), path.len());
                if k.parse::<u64>().is_ok() {
                    key.push_str(".#");
                } else {
                    key.push('.');
                    key.push_str(k);
                }
                path.push('.');
                path.push_str(k);
                flatten(item, key, path, out)?;
                key.truncate(kl);
                path.truncate(pl);
            }
        }
        other => out.push((format!("{key}={other}"), path.clone(), 0.0)),
    }
    Ok(())
}
