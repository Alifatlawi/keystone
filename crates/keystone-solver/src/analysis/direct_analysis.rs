//! Direct analysis method (AISC 360-16 Chapter C) stiffness reductions and checks.

use super::prepared::Prepared;
use keystone_core::*;

/// Smallest τb used in the analysis: a member whose αPr reaches Pns would
/// otherwise lose all flexural stiffness.
pub(crate) const TAU_B_MIN: f64 = 0.05;

impl<'a> Prepared<'a> {
    /// Reports steel members whose αPr reaches Pns (τb would vanish) and steel
    /// without a yield stress (τb cannot be evaluated).
    pub(crate) fn direct_analysis_warnings(&self, d: DirectAnalysis, axial: &[f64], alpha: f64, warnings: &mut Vec<String>) {
        if d.tau_b != TauB::Iterate {
            return;
        }
        let mut over = Vec::new();
        let mut no_fy = Vec::new();
        for (e, steel) in self.element_steel.iter().enumerate() {
            let Some(pns) = *steel else { continue };
            let name = &self.model.frames[self.frame_ids[self.element_frame[e]]].name;
            if !(pns > 0.0) {
                no_fy.push(name.clone());
            } else if d.tau_b_factor(-axial[e] / alpha, pns) < TAU_B_MIN {
                over.push(name.clone());
            }
        }
        over.dedup();
        no_fy.dedup();
        if !over.is_empty() {
            warnings.push(format!(
                "direct analysis: αPr reaches the axial yield strength Pns in frame(s) {}; τb is limited to {TAU_B_MIN}",
                over.join(", ")
            ));
        }
        if !no_fy.is_empty() {
            warnings.push(format!(
                "direct analysis: steel frame(s) {} have no yield stress Fy; τb = 1 is used",
                no_fy.join(", ")
            ));
        }
    }
}
