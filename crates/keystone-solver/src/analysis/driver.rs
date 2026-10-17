//! Entry points: run every case and combination of a model.

use crate::analysis::combos::evaluate_combinations;
use crate::error::AnalysisError;
use crate::results::*;
use super::prepared::Prepared;
use super::time_history;
use keystone_core::*;
use std::collections::BTreeMap;
use std::time::Instant;

/// Inputs of an analysis that come from outside the model (from the
/// design code a front end has selected).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AnalysisInputs {
    /// Axial yield strength Pns (N) of steel frames for τb of the direct
    /// analysis method, replacing Fy·Ag: AISC 360 C2.3 takes Fy·Ae for
    /// slender-element sections (Ae of E7 at Fn = Fy), which the design
    /// crate computes (`keystone_design::steel::aisc360::direct_analysis_pns`).
    pub pns: BTreeMap<FrameId, f64>,
}

/// Runs every load case and combination in the model.
pub fn analyze(model: &Model) -> Result<AnalysisResults, AnalysisError> {
    analyze_with(model, &AnalysisInputs::default())
}

/// [`analyze`] with inputs from outside the model.
pub fn analyze_with(model: &Model, inputs: &AnalysisInputs) -> Result<AnalysisResults, AnalysisError> {
    let start = Instant::now();
    let mut prepared = Prepared::new(model)?;
    if !inputs.pns.is_empty() {
        for (e, steel) in prepared.element_steel.iter_mut().enumerate() {
            let frame = prepared.frame_ids[prepared.element_frame[e]];
            if let (Some(pns), Some(own)) = (inputs.pns.get(&frame), steel.as_mut()) {
                *own = *pns;
            }
        }
    }
    let prepared = prepared;
    let mut warnings = prepared.warnings.clone();
    let mut stats = AnalysisStats {
        joints: prepared.joint_ids.len(),
        frames: prepared.frame_ids.len(),
        frame_elements: prepared.elements.len(),
        areas: prepared.area_ids.len(),
        equations: prepared.neq,
        profile: prepared.skyline_profile(),
        solver: prepared.solver.name(),
        factor_entries: 0,
        pdelta_iterations: None,
        elapsed_ms: 0.0,
        area_elements: if prepared.mesh.is_empty() { 0 } else { prepared.shells.len() },
        mesh_joints: prepared.generated.iter().filter(|g| g.area().is_some()).count(),
    };

    let zero_axial = vec![0.0; prepared.elements.len()];
    // Cases switched off ("to solve") are left out unless a combination or
    // an analysed case needs them.
    let analysed = model.cases_to_analyse();
    let skipped = model.cases.len() - analysed.len();
    if skipped > 0 {
        warnings.push(
            Message::info(format!("{skipped} load case(s) not analysed: they are switched off and no combination or other case needs them"))
                .help("Switch \"Analyse this case\" on in Define › Load cases… to get their results.")
                .open(Topic::LoadCases),
        );
    }
    let cases_iter = || model.cases.iter().filter(|(id, _)| analysed.contains(id));
    // Response spectrum and time history cases are evaluated after the others.
    let solved = |c: &&LoadCase| !matches!(c.kind, LoadCaseKind::ResponseSpectrum { .. } | LoadCaseKind::LinearTimeHistory { .. });
    let needs_pdelta = cases_iter().map(|(_, c)| c).filter(solved).any(|c| c.uses_pdelta());
    let needs_base = cases_iter().map(|(_, c)| c).filter(solved).any(|c| !c.uses_pdelta());

    let base = if needs_base { Some(prepared.factorize(&zero_axial, None, &mut warnings, false)?) } else { None };
    if let Some(b) = &base {
        stats.factor_entries = b.matrix.stored_entries();
    }
    // With the direct analysis method the static P-Delta state carries the
    // reduced stiffness; modal cases keep the unreduced one (`pdelta_modal`).
    let (pdelta, pdelta_modal) = if needs_pdelta {
        let opts = model.options.p_delta.as_ref().ok_or_else(|| {
            AnalysisError::InvalidModel("a load case uses the P-Delta stiffness, but no P-Delta loads are defined (Analyze › Analysis options… › P-Delta)".into())
        })?;
        let (axial, iterations, scales) = prepared.pdelta_axial_forces(opts, &mut warnings)?;
        stats.pdelta_iterations = Some(iterations);
        let modal_pdelta = cases_iter().any(|(_, c)| matches!(c.kind, LoadCaseKind::Modal { use_pdelta: true, .. }));
        let unreduced = if scales.is_some() && modal_pdelta {
            Some(prepared.factorize(&axial, None, &mut warnings, true)?)
        } else {
            None
        };
        let f = prepared.factorize(&axial, scales, &mut warnings, true)?;
        stats.factor_entries = stats.factor_entries.max(f.matrix.stored_entries());
        (Some(f), unreduced)
    } else {
        (None, None)
    };
    let pdelta_for_modal = pdelta_modal.as_ref().or(pdelta.as_ref());

    let mut cases = BTreeMap::new();
    for (id, case) in cases_iter() {
        let pick = |use_pdelta: bool| if use_pdelta { pdelta.as_ref().unwrap() } else { base.as_ref().unwrap() };
        let result = match &case.kind {
            LoadCaseKind::LinearStatic { loads, use_pdelta } => {
                let state = pick(*use_pdelta);
                let case_loads = prepared.case_loads(loads, &mut warnings, &case.name);
                CaseResult::Static(prepared.solve_static(state, &case_loads))
            }
            LoadCaseKind::Modal { modes, use_pdelta, target } => {
                let state = if *use_pdelta { pdelta_for_modal.unwrap() } else { base.as_ref().unwrap() };
                CaseResult::Modal(prepared.modal(state, *modes, target.as_ref(), &mut warnings, &case.name)?)
            }
            LoadCaseKind::ResponseSpectrum { .. } | LoadCaseKind::LinearTimeHistory { .. } => continue,
        };
        cases.insert(id, result);
    }

    // Response spectrum cases use the modal results computed above.
    for (id, case) in cases_iter() {
        if let LoadCaseKind::ResponseSpectrum { modal_case, loads, modal_combination, directional_combination, damping, rules } = &case.kind {
            let Some(CaseResult::Modal(modal)) = cases.get(modal_case) else {
                return Err(AnalysisError::Spectrum(format!("case '{}': its modal case has no results", case.name)));
            };
            // Accidental torsion: the seismic definition's torsion pattern of
            // each horizontal direction the case loads, solved statically
            // with the stiffness of the modal case.
            let mut torsion = Vec::new();
            if rules.torsion {
                let modal_pdelta = model.cases.get(*modal_case).is_some_and(|c| c.uses_pdelta());
                let state = if modal_pdelta { pdelta_for_modal } else { base.as_ref() };
                for dir in 0..2 {
                    if !loads.iter().any(|l| l.direction == dir && l.scale != 0.0) {
                        continue;
                    }
                    let pattern = model.seismic.as_ref().and_then(|s| s.generated_direction(dir)).and_then(|g| g.torsion).filter(|&p| model.patterns.contains(p));
                    if let (Some(p), Some(state)) = (pattern, state) {
                        let case_loads = prepared.case_loads(&[PatternFactor { pattern: p, factor: 1.0 }], &mut warnings, &case.name);
                        torsion.push(crate::analysis::spectrum::TorsionStatic {
                            direction: dir,
                            pattern: model.patterns[p].name.clone(),
                            result: prepared.solve_static(state, &case_loads),
                        });
                    }
                }
            }
            let r = crate::analysis::spectrum::response_spectrum(
                model,
                &case.name,
                modal,
                loads,
                *modal_combination,
                *directional_combination,
                *damping,
                rules,
                torsion,
            )?;
            if let Some(applied) = &r.rules {
                for d in &applied.directions {
                    let dl = ["X", "Y", "Z"][d.direction.min(2)];
                    let mut parts = Vec::new();
                    if let Some(v) = d.static_base_shear {
                        parts.push(format!(
                            "Vt = {:.1} kN, V = {:.1} kN: forces × {:.3}, displacements × {:.3}",
                            d.spectrum_base_shear / 1e3,
                            v / 1e3,
                            d.force_factor,
                            d.displacement_factor
                        ));
                    }
                    if let Some(p) = &d.torsion {
                        parts.push(format!("accidental torsion of {p} added (±)"));
                    }
                    warnings.push(
                        Message::info(format!("Response spectrum case '{}', {dl}: {}.", case.name, parts.join("; ")))
                            .help("The calculation is in the case's trace (Define › Load cases…).")
                            .open(Topic::LoadCases),
                    );
                }
            }
            cases.insert(id, CaseResult::Spectrum(r));
        }
    }

    // Time history cases (modal superposition uses the modal results above).
    for (id, case) in cases_iter() {
        let LoadCaseKind::LinearTimeHistory { method, loads, steps, dt } = &case.kind else { continue };
        let r = match *method {
            TimeHistoryMethod::ModalSuperposition { modal_case, damping } => {
                let Some(CaseResult::Modal(modal)) = cases.get(&modal_case) else {
                    return Err(AnalysisError::TimeHistory(format!("case '{}': its modal case has no results", case.name)));
                };
                let modal_pdelta = model.cases.get(modal_case).is_some_and(|c| c.uses_pdelta());
                let state = if modal_pdelta { pdelta_for_modal } else { base.as_ref() };
                let axial = state.map_or(zero_axial.as_slice(), |s| s.axial.as_slice());
                prepared.time_history_modal(&case.name, modal, axial, loads, damping, *steps, *dt, &mut warnings)?
            }
            TimeHistoryMethod::DirectIntegration { damping, gamma, beta, alpha } => {
                let params = time_history::Newmark { gamma, beta, alpha, damping };
                prepared.time_history_direct(&case.name, loads, params, *steps, *dt, &mut warnings)?
            }
        };
        cases.insert(id, CaseResult::TimeHistory(r));
    }

    let combos = evaluate_combinations(model, &cases)?;
    stats.elapsed_ms = start.elapsed().as_secs_f64() * 1e3;
    warnings.dedup();
    // Messages that name objects only in their text get them as links.
    let warnings = warnings.into_iter().map(|w| w.linked(model)).collect();
    Ok(AnalysisResults { cases, combos, warnings, stats, mesh: prepared.mesh.clone() })
}

/// Gravity load (positive downward) that `pattern` puts on every joint: its
/// joint loads plus the equivalent joint loads (fixed-end forces) of its frame
/// and area loads and self weight. These are the `Yi` from which notional
/// loads are computed (AISC 360-16 C2.2b). Joints without load are left out.
pub fn gravity_joint_loads(model: &Model, pattern: PatternId) -> Result<Vec<(JointId, f64)>, AnalysisError> {
    let prepared = Prepared::new(model)?;
    let mut scratch = Vec::new();
    let y: Vec<[f64; 1]> = prepared.gravity_joint_loads(pattern, &mut scratch, "gravity").into_iter().map(|v| [v]).collect();
    let y: Vec<f64> = prepared.lump_to_joints(y).into_iter().map(|v| v[0]).collect();
    Ok(prepared.joint_ids.iter().copied().zip(y).filter(|(_, v)| *v != 0.0).collect())
}

/// Joint forces [Fx, Fy, Fz] of one pattern as the analysis applies them,
/// including the notional loads derived from a gravity pattern (joints with
/// joint loads only; member and area loads are not included).
pub fn pattern_joint_forces(model: &Model, pattern: PatternId) -> Result<Vec<(JointId, [f64; 3])>, AnalysisError> {
    let prepared = Prepared::new(model)?;
    let mut scratch = Vec::new();
    let loads = prepared.case_loads(&[PatternFactor { pattern, factor: 1.0 }], &mut scratch, "pattern");
    Ok(prepared
        .joint_ids
        .iter()
        .copied()
        .zip(prepared.lump_to_joints(loads.joint))
        .map(|(j, f)| (j, [f[0], f[1], f[2]]))
        .filter(|(_, f)| f.iter().any(|v| *v != 0.0))
        .collect())
}

/// Lumped mass of every joint per global DOF [UX, UY, UZ, RX, RY, RZ] (kg,
/// kg·m²) from the model's mass source, exactly as modal analysis assembles
/// it: element self mass shared between the element's joints, joint masses,
/// and gravity loads of the mass-source patterns divided by g. Joints without
/// mass are left out. Used by the seismic load generators for storey weights.
pub fn joint_masses(model: &Model) -> Result<Vec<(JointId, [f64; 6])>, AnalysisError> {
    let prepared = Prepared::new(model)?;
    let mut scratch = Vec::new();
    let masses = prepared.lump_to_joints(prepared.joint_masses(&mut scratch));
    Ok(prepared.joint_ids.iter().copied().zip(masses).filter(|(_, m)| m.iter().any(|v| *v != 0.0)).collect())
}

/// The analysis mesh of the model's meshed areas (empty when no area is
/// meshed), as the analysis would make it: for the mesh display before an
/// analysis has run.
pub fn analysis_mesh(model: &Model) -> Result<crate::results::AnalysisMesh, AnalysisError> {
    if !super::area_mesh::any_meshed(model) {
        return Ok(Default::default());
    }
    Ok(Prepared::new(model)?.mesh)
}
