//! P-Delta iteration for the axial forces that stress the stiffness.

use crate::error::AnalysisError;
use super::prepared::Prepared;
use super::direct_analysis::TAU_B_MIN;
use keystone_core::*;

impl<'a> Prepared<'a> {
    /// Axial forces of the P-Delta loads, found by iteration, with the
    /// direct analysis method stiffness factors when the method is on.
    ///
    /// Direct analysis (AISC 360-16 C2.3): every steel element gets 0.8·EA and
    /// 0.8·τb·EI, with τb from αPr/Pns of the previous iteration (C2-2a/b) or
    /// τb = 1; the axial forces are multiplied by α (1.6 for ASD, C2.1(4)).
    #[allow(clippy::type_complexity)]
    pub(crate) fn pdelta_axial_forces(
        &self,
        opts: &PDeltaOptions,
        warnings: &mut Vec<Message>,
    ) -> Result<(Vec<f64>, usize, Option<Vec<[f64; 2]>>), AnalysisError> {
        let loads = self.case_loads(&opts.loads, warnings, "P-Delta");
        if !self.shells.is_empty() {
            warnings.push(
                Message::info("P-Delta: the geometric stiffness of frames is included, that of areas (shells) is not")
                    .help("Walls and slabs carrying large in-plane compression are not checked for second-order effects; check them separately if they matter."),
            );
        }
        let dam = opts.direct_analysis;
        let alpha = dam.map_or(1.0, |d| d.alpha());
        let scales_for = |axial: &[f64]| -> Option<Vec<[f64; 2]>> {
            let d = dam?;
            Some(
                self.element_steel
                    .iter()
                    .zip(axial)
                    .map(|(steel, &p)| match steel {
                        // `p` already includes α; τb takes Pr without it.
                        Some(pns) => [0.8, 0.8 * d.tau_b_factor(-p / alpha, *pns).max(TAU_B_MIN)],
                        None => [1.0, 1.0],
                    })
                    .collect(),
            )
        };
        let mut axial = vec![0.0; self.elements.len()];
        let mut previous: Option<Vec<f64>> = None;
        let max_iterations = opts.max_iterations.max(2);
        for iteration in 1..=max_iterations {
            let mut scratch = Vec::new();
            let state = self.factorize(&axial, scales_for(&axial), &mut scratch, iteration > 1)?;
            let (disp, forces, _) = self.solve_raw(&state, &loads);
            let u: Vec<f64> = disp.iter().flatten().copied().collect();
            let new_axial: Vec<f64> = forces.iter().map(|f| alpha * 0.5 * (f[6] - f[0])).collect();
            if let Some(prev) = &previous {
                let norm = u.iter().map(|v| v * v).sum::<f64>().sqrt();
                let change = u.iter().zip(prev).map(|(a, b)| (a - b).powi(2)).sum::<f64>().sqrt();
                if change <= opts.tolerance * norm || norm == 0.0 {
                    let scales = scales_for(&new_axial);
                    if let Some(d) = dam {
                        self.direct_analysis_warnings(d, &new_axial, alpha, warnings);
                    }
                    return Ok((new_axial, iteration, scales));
                }
            }
            previous = Some(u);
            axial = new_axial;
        }
        Err(AnalysisError::PDeltaNotConverged(max_iterations))
    }
}
